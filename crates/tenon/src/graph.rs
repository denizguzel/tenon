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
    #[cfg(test)]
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
struct Lane<K> {
    expects: K,
    color: u32,
}

/// Lays out rows one by one. Keep one per log; feed it every commit in order.
///
/// `K` identifies commits; the history list uses compact binary ids. The state is cheap to
/// clone, so a long log can keep a copy every few hundred rows and lay out any stretch of
/// rows again from the copy before it instead of keeping every row's lines.
#[derive(Debug, Clone)]
pub(crate) struct GraphLayout<K = CommitId> {
    lanes: Vec<Option<Lane<K>>>,
    palette_size: u32,
    next_color: u32,
}

impl<K: Eq + Clone> GraphLayout<K> {
    /// `palette_size` is the number of lane colors; must be at least 1.
    pub(crate) fn new(palette_size: usize) -> Self {
        Self {
            lanes: Vec::new(),
            palette_size: u32::try_from(palette_size.max(1)).unwrap_or(u32::MAX),
            next_color: 0,
        }
    }

    /// The number of lanes open between the last row and the next, gaps included.
    pub(crate) fn lanes(&self) -> usize {
        self.lanes.len()
    }

    fn take_color(&mut self) -> u32 {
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
    #[cfg(test)]
    pub(crate) fn push(&mut self, id: &K, parents: &[K]) -> GraphRow {
        self.push_drawn(id, parents, usize::MAX)
    }

    /// Lays out the next commit, keeping only the lines that touch the first `drawn`
    /// columns: a history with hundreds of lanes open shows a dozen.
    pub(crate) fn push_drawn(&mut self, id: &K, parents: &[K], drawn: usize) -> GraphRow {
        let mut segments = Vec::new();
        let (column, color, _) = self.step(id, parents, Some((&mut segments, drawn)));
        GraphRow {
            column,
            color,
            segments,
            is_merge: parents.len() > 1,
        }
    }

    /// Lays out the next commit without its lines, for a pass that only keeps the state;
    /// returns the number of columns the row touches, like [`GraphRow::width`].
    pub(crate) fn advance(&mut self, id: &K, parents: &[K]) -> usize {
        self.step(id, parents, None).2
    }

    /// Lays out the next commit: its column, its color and its width, with its lines into
    /// `segments` if given.
    fn step(
        &mut self,
        id: &K,
        parents: &[K],
        mut segments: Option<(&mut Vec<Segment>, usize)>,
    ) -> (usize, usize, usize) {
        let expects =
            |lane: &Option<Lane<K>>| lane.as_ref().is_some_and(|lane| &lane.expects == id);
        let first = self.lanes.iter().position(expects);
        let (column, color) = match first {
            Some(column) => {
                let color = self.lanes[column].as_ref().map_or(0, |lane| lane.color);
                (column, color)
            }
            // A branch tip: nothing above leads here.
            None => {
                let column = self.free_slot();
                (column, self.take_color())
            }
        };
        let mut width = column + 1;

        // Lines from above: into the dot, or straight through.
        for (lane_column, slot) in self.lanes.iter_mut().enumerate() {
            let Some(lane) = slot else { continue };
            width = width.max(lane_column + 1);
            let into_dot = &lane.expects == id;
            let to = if into_dot {
                (column, Anchor::Center)
            } else {
                (lane_column, Anchor::Bottom)
            };
            if let Some((segments, drawn)) = segments.as_mut()
                && lane_column.min(to.0) < *drawn
            {
                segments.push(Segment {
                    from: (lane_column, Anchor::Top),
                    to,
                    color: lane.color as usize,
                });
            }
            if into_dot {
                *slot = None;
            }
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
                    if column >= self.lanes.len() {
                        self.lanes.resize(column + 1, None);
                    }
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
            width = width.max(target + 1);
            if let Some((segments, drawn)) = segments.as_mut()
                && column.min(target) < *drawn
            {
                segments.push(Segment {
                    from: (column, Anchor::Center),
                    to: (target, Anchor::Bottom),
                    color: if index == 0 { color } else { lane_color } as usize,
                });
            }
        }

        while self.lanes.last().is_some_and(Option::is_none) {
            self.lanes.pop();
        }
        (column, color as usize, width)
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

    #[test]
    fn advance_matches_push_and_a_clone_continues_alike() {
        let rows: &[(&str, &[&str])] = &[
            ("m", &["a", "s"]),
            ("t", &["s"]),
            ("s", &["base"]),
            ("a", &["base"]),
            ("base", &[]),
        ];
        let mut pushed = GraphLayout::new(8);
        let mut advanced = GraphLayout::new(8);
        let mut copy = None;
        for (ix, (commit, parents)) in rows.iter().enumerate() {
            let parents: Vec<CommitId> = parents.iter().map(|p| id(p)).collect();
            if ix == 2 {
                copy = Some(advanced.clone());
            }
            let row = pushed.push(&id(commit), &parents);
            assert_eq!(advanced.advance(&id(commit), &parents), row.width());
        }
        // Laying out from the copy gives the same rows as the first pass.
        let mut copy = copy.expect("taken at row 2");
        let mut again = GraphLayout::new(8);
        let first: Vec<GraphRow> = rows
            .iter()
            .map(|(commit, parents)| {
                let parents: Vec<CommitId> = parents.iter().map(|p| id(p)).collect();
                again.push(&id(commit), &parents)
            })
            .collect();
        for (ix, (commit, parents)) in rows.iter().enumerate().skip(2) {
            let parents: Vec<CommitId> = parents.iter().map(|p| id(p)).collect();
            assert_eq!(copy.push(&id(commit), &parents), first[ix]);
        }
    }
}
