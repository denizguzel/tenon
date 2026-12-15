//! A copy of today's lane layout (`crates/tenon/src/graph.rs`, which is private to the
//! window's crate), as the reference the new layout must match line for line. Only the
//! layout logic is copied; keep it in step with that file.

#![allow(dead_code, unreachable_pub)]

pub use tenon_graph::Anchor;

/// The graph cell of one commit row, as today's layout makes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    pub column: usize,
    pub color: usize,
    pub segments: Vec<RefSegment>,
    pub is_merge: bool,
}

/// A segment with today's column type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefSegment {
    pub from: (usize, Anchor),
    pub to: (usize, Anchor),
    pub color: usize,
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
pub struct GraphLayout<K> {
    lanes: Vec<Option<Lane<K>>>,
    palette_size: u32,
    next_color: u32,
}

impl<K: Eq + Clone> GraphLayout<K> {
    /// `palette_size` is the number of lane colors; must be at least 1.
    pub fn new(palette_size: usize) -> Self {
        Self {
            lanes: Vec::new(),
            palette_size: u32::try_from(palette_size.max(1)).unwrap_or(u32::MAX),
            next_color: 0,
        }
    }

    /// The number of lanes open between the last row and the next, gaps included.
    pub fn lanes(&self) -> usize {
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
    pub fn push(&mut self, id: &K, parents: &[K]) -> GraphRow {
        self.push_drawn(id, parents, usize::MAX)
    }

    /// Lays out the next commit, keeping only the lines that touch the first `drawn`
    /// columns: a history with hundreds of lanes open shows a dozen.
    pub fn push_drawn(&mut self, id: &K, parents: &[K], drawn: usize) -> GraphRow {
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
    pub fn advance(&mut self, id: &K, parents: &[K]) -> usize {
        self.step(id, parents, None).2
    }

    /// Lays out the next commit: its column, its color and its width, with its lines into
    /// `segments` if given.
    fn step(
        &mut self,
        id: &K,
        parents: &[K],
        mut segments: Option<(&mut Vec<RefSegment>, usize)>,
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
                segments.push(RefSegment {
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
                segments.push(RefSegment {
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
