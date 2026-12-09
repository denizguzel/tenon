//! Commit graph layout: which column every commit's dot sits in and which lines cross each
//! row. Pure and GPUI-free; the history view only paints what this computes.
//!
//! Commits arrive in topological order (children before parents), one page at a time, so
//! the layout is incremental: [`GraphLayout::push`] lays out one more row.

use tenon_model::CommitId;

/// Where a line starts or ends inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    /// The top edge of the row.
    Top,
    /// The dot's vertical center.
    Center,
    /// The bottom edge of the row.
    Bottom,
}

/// A straight or diagonal line segment inside one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) from: (usize, Anchor),
    pub(crate) to: (usize, Anchor),
    /// Index into the lane palette.
    pub(crate) color: usize,
}

/// The graph cell of one commit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphRow {
    /// Column of the commit's dot.
    pub(crate) column: usize,
    /// Palette index of the dot.
    pub(crate) color: usize,
    pub(crate) segments: Vec<Segment>,
    /// Whether the commit is a merge (drawn as a different dot).
    pub(crate) is_merge: bool,
}

impl GraphRow {
    /// Number of columns this row touches.
    pub(crate) fn width(&self) -> usize {
        self.segments
            .iter()
            .flat_map(|s| [s.from.0, s.to.0])
            .chain([self.column])
            .max()
            .map_or(0, |max| max + 1)
    }
}

/// A lane: a vertical line waiting for a commit further down.
#[derive(Debug, Clone)]
struct Lane {
    expects: CommitId,
    color: usize,
}

/// Lays out rows one by one. Keep one per log; feed it every commit in order.
#[derive(Debug)]
pub(crate) struct GraphLayout {
    lanes: Vec<Option<Lane>>,
    palette_size: usize,
    next_color: usize,
}

impl GraphLayout {
    /// `palette_size` is the number of lane colors; must be at least 1.
    pub(crate) fn new(palette_size: usize) -> Self {
        Self {
            lanes: Vec::new(),
            palette_size: palette_size.max(1),
            next_color: 0,
        }
    }

    fn take_color(&mut self) -> usize {
        let color = self.next_color;
        self.next_color = (self.next_color + 1) % self.palette_size;
        color
    }

    fn free_slot(&mut self) -> usize {
        match self.lanes.iter().position(Option::is_none) {
            Some(slot) => slot,
            None => {
                self.lanes.push(None);
                self.lanes.len() - 1
            }
        }
    }

    /// Lays out the next commit.
    pub(crate) fn push(&mut self, id: &CommitId, parents: &[CommitId]) -> GraphRow {
        let expecting: Vec<usize> = self
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, lane)| lane.as_ref().is_some_and(|lane| &lane.expects == id))
            .map(|(column, _)| column)
            .collect();

        let mut segments = Vec::new();
        let (column, color) = match expecting.first() {
            Some(&column) => {
                let color = self.lanes[column].as_ref().map_or(0, |lane| lane.color);
                (column, color)
            }
            // A branch tip: nothing above leads here.
            None => {
                let column = self.free_slot();
                (column, self.take_color())
            }
        };

        // Lines from above: into the dot, or straight through.
        for (lane_column, lane) in self.lanes.iter().enumerate() {
            let Some(lane) = lane else { continue };
            if expecting.contains(&lane_column) {
                segments.push(Segment {
                    from: (lane_column, Anchor::Top),
                    to: (column, Anchor::Center),
                    color: lane.color,
                });
            } else {
                segments.push(Segment {
                    from: (lane_column, Anchor::Top),
                    to: (lane_column, Anchor::Bottom),
                    color: lane.color,
                });
            }
        }
        for &lane_column in &expecting {
            self.lanes[lane_column] = None;
        }

        // Lines down to the parents.
        for (index, parent) in parents.iter().enumerate() {
            let existing = self
                .lanes
                .iter()
                .position(|lane| lane.as_ref().is_some_and(|lane| &lane.expects == parent));
            let (target, lane_color) = match (index, existing) {
                // The first parent continues in the commit's own column...
                (0, _) => {
                    self.lanes[column] = Some(Lane {
                        expects: parent.clone(),
                        color,
                    });
                    (column, color)
                }
                // ...other parents join a lane already heading there...
                (_, Some(target)) => {
                    let lane_color = self.lanes[target].as_ref().map_or(color, |lane| lane.color);
                    (target, lane_color)
                }
                // ...or open a new one.
                (_, None) => {
                    let target = self.free_slot();
                    let lane_color = self.take_color();
                    self.lanes[target] = Some(Lane {
                        expects: parent.clone(),
                        color: lane_color,
                    });
                    (target, lane_color)
                }
            };
            segments.push(Segment {
                from: (column, Anchor::Center),
                to: (target, Anchor::Bottom),
                color: if index == 0 { color } else { lane_color },
            });
        }

        while self.lanes.last().is_some_and(Option::is_none) {
            self.lanes.pop();
        }

        GraphRow {
            column,
            color,
            segments,
            is_merge: parents.len() > 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> CommitId {
        CommitId(name.into())
    }

    /// Lays out `(commit, parents)` rows.
    fn layout(rows: &[(&str, &[&str])]) -> Vec<GraphRow> {
        let mut graph = GraphLayout::new(8);
        rows.iter()
            .map(|(commit, parents)| {
                let parents: Vec<CommitId> = parents.iter().map(|p| id(p)).collect();
                graph.push(&id(commit), &parents)
            })
            .collect()
    }

    #[test]
    fn linear_history_stays_in_one_column() {
        let rows = layout(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert!(rows.iter().all(|row| row.column == 0 && row.width() == 1));
        assert!(rows.iter().all(|row| row.color == rows[0].color));
        // The root has a line coming in from above but none going down.
        assert_eq!(
            rows[2].segments,
            vec![Segment {
                from: (0, Anchor::Top),
                to: (0, Anchor::Center),
                color: rows[0].color
            }]
        );
    }

    #[test]
    fn merge_opens_a_lane_that_rejoins() {
        // m merges side branch s into main; both come from base.
        let rows = layout(&[
            ("m", &["a", "s"]),
            ("s", &["base"]),
            ("a", &["base"]),
            ("base", &[]),
        ]);
        assert!(rows[0].is_merge);
        assert_eq!(rows[0].column, 0);
        assert_eq!(rows[1].column, 1, "the side branch gets its own column");
        assert_eq!(rows[2].column, 0);
        // a passes straight through column 1's lane heading to base.
        assert!(rows[2].segments.contains(&Segment {
            from: (1, Anchor::Top),
            to: (1, Anchor::Bottom),
            color: rows[1].color,
        }));
        // base collects both lanes.
        assert_eq!(rows[3].column, 0);
        let into_base: Vec<_> = rows[3]
            .segments
            .iter()
            .filter(|s| s.to == (0, Anchor::Center))
            .collect();
        assert_eq!(into_base.len(), 2);
        assert_ne!(rows[0].color, rows[1].color);
    }

    #[test]
    fn two_tips_get_two_columns_and_free_slots_are_reused() {
        let rows = layout(&[
            ("x", &["base"]),
            ("y", &["base"]),
            ("base", &[]),
            ("z", &[]),
        ]);
        assert_eq!(rows[0].column, 0);
        assert_eq!(rows[1].column, 1);
        assert_eq!(rows[2].column, 0);
        assert_eq!(rows[2].width(), 2);
        // After base, every lane is closed, so the next tip starts at column 0 again.
        assert_eq!(rows[3].column, 0);
        assert_eq!(rows[3].width(), 1);
    }

    #[test]
    fn layout_continues_across_pages() {
        let mut graph = GraphLayout::new(8);
        let first = graph.push(&id("b"), &[id("a")]);
        // A later page starts with the parent; the lane is still waiting for it.
        let second = graph.push(&id("a"), &[]);
        assert_eq!(first.column, second.column);
        assert_eq!(first.color, second.color);
    }
}
