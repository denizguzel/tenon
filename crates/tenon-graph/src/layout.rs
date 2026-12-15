//! The lane layout: which column every commit's dot sits in and which lines cross each
//! row. It draws exactly what History's layout today draws (`crates/tenon/src/graph.rs`:
//! same columns, colors and lines, in the same order) but every row costs about the same
//! however many lanes are open, where today's scans every lane for every row (the Linux
//! kernel has up to 701 lanes open at once):
//!
//! - the lowest lane waiting for a commit is found through a small hash map from commit to
//!   lane, the other lanes waiting for the same commit through a chain kept in lane order;
//! - the first free lane comes from a bit set of the occupied lanes, a word at a time;
//! - a row's lines are only made for the lanes a list draws (the first `drawn` columns,
//!   plus lanes further right that end in a dot inside them), and passes that only keep
//!   the state make none.
//!
//! The state between two rows ([`Lanes`]) is small, so [`Checkpoints`] keeps a copy every
//! few hundred rows and any stretch of rows is laid out again from the copy before it.

use crate::dag::NONE;

/// Where a line starts or ends inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Anchor {
    /// The top edge of the row.
    Top,
    /// The dot's vertical center.
    Center,
    /// The bottom edge of the row.
    Bottom,
}

/// A straight or diagonal line inside one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Segment {
    pub from: (u32, Anchor),
    pub to: (u32, Anchor),
    /// Index into the lane palette.
    pub color: u32,
}

/// The graph cell of one row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GraphRow {
    /// Column of the commit's dot.
    pub column: u32,
    /// Palette index of the dot.
    pub color: u32,
    /// The lines through the row, in the order today's layout makes them.
    pub segments: Vec<Segment>,
    /// Whether the commit is a merge (drawn as a different dot).
    pub is_merge: bool,
}

/// A map from commit (node) to the lowest lane waiting for it: open addressing with linear
/// probing, small enough to stay in the processor's cache.
#[derive(Debug, Clone)]
struct HeadMap {
    keys: Vec<u32>,
    values: Vec<u32>,
    len: usize,
}

impl HeadMap {
    fn new() -> Self {
        Self {
            keys: vec![NONE; 64],
            values: vec![0; 64],
            len: 0,
        }
    }

    fn mask(&self) -> usize {
        self.keys.len() - 1
    }

    fn slot(&self, key: u32) -> usize {
        ((u64::from(key).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize) & self.mask()
    }

    fn get(&self, key: u32) -> u32 {
        let mut i = self.slot(key);
        loop {
            let k = self.keys[i];
            if k == key {
                return self.values[i];
            }
            if k == NONE {
                return NONE;
            }
            i = (i + 1) & self.mask();
        }
    }

    fn insert(&mut self, key: u32, value: u32) {
        if (self.len + 1) * 2 > self.keys.len() {
            self.grow();
        }
        let mut i = self.slot(key);
        loop {
            let k = self.keys[i];
            if k == key {
                self.values[i] = value;
                return;
            }
            if k == NONE {
                self.keys[i] = key;
                self.values[i] = value;
                self.len += 1;
                return;
            }
            i = (i + 1) & self.mask();
        }
    }

    fn grow(&mut self) {
        let size = self.keys.len() * 2;
        let keys = std::mem::replace(&mut self.keys, vec![NONE; size]);
        let values = std::mem::replace(&mut self.values, vec![0; size]);
        self.len = 0;
        for (key, value) in keys.into_iter().zip(values) {
            if key != NONE {
                self.insert(key, value);
            }
        }
    }

    fn remove(&mut self, key: u32) {
        let mask = self.mask();
        let mut i = self.slot(key);
        loop {
            let k = self.keys[i];
            if k == NONE {
                return;
            }
            if k == key {
                break;
            }
            i = (i + 1) & mask;
        }
        // Backward shift: move later entries of the probe run into the hole.
        let mut j = i;
        loop {
            j = (j + 1) & mask;
            let k = self.keys[j];
            if k == NONE {
                break;
            }
            let home = self.slot(k);
            // Entry `j` may move to `i` unless its home lies cyclically in (i, j].
            let stays = if i <= j {
                home > i && home <= j
            } else {
                home > i || home <= j
            };
            if !stays {
                self.keys[i] = k;
                self.values[i] = self.values[j];
                i = j;
            }
        }
        self.keys[i] = NONE;
        self.len -= 1;
    }

    fn clear(&mut self) {
        self.keys.fill(NONE);
        self.len = 0;
    }
}

/// The lanes open between two rows, and what the next row needs to lay itself out.
#[derive(Debug, Clone)]
pub(crate) struct Lanes {
    /// The commit (node) each lane waits for; [`NONE`] for a free lane. The last lane is
    /// never free.
    pub(crate) expects: Vec<u32>,
    pub(crate) colors: Vec<u8>,
    /// The next higher lane waiting for the same commit.
    next: Vec<u32>,
    occupied: Vec<u64>,
    heads: HeadMap,
    palette: u32,
    next_color: u32,
}

impl Lanes {
    /// `palette` lane colors, between 1 and 256.
    pub(crate) fn new(palette: u32) -> Self {
        Self {
            expects: Vec::new(),
            colors: Vec::new(),
            next: Vec::new(),
            occupied: Vec::new(),
            heads: HeadMap::new(),
            palette: palette.clamp(1, 256),
            next_color: 0,
        }
    }

    fn take_color(&mut self) -> u32 {
        let color = self.next_color;
        self.next_color = (self.next_color + 1) % self.palette;
        color
    }

    fn free_slot(&mut self) -> u32 {
        let len = self.expects.len();
        let lane = self
            .occupied
            .iter()
            .position(|&word| word != u64::MAX)
            .map_or(self.occupied.len() * 64, |ix| {
                ix * 64 + self.occupied[ix].trailing_ones() as usize
            });
        if lane < len {
            return lane as u32;
        }
        self.expects.push(NONE);
        self.colors.push(0);
        self.next.push(NONE);
        len as u32
    }

    fn set_bit(&mut self, lane: u32, on: bool) {
        let word = lane as usize / 64;
        if word >= self.occupied.len() {
            self.occupied.resize(word + 1, 0);
        }
        let bit = 1u64 << (lane % 64);
        if on {
            self.occupied[word] |= bit;
        } else {
            self.occupied[word] &= !bit;
        }
    }

    /// Opens lane `lane` (free) towards `commit`.
    fn open(&mut self, lane: u32, commit: u32, color: u32) {
        let l = lane as usize;
        self.expects[l] = commit;
        self.colors[l] = color as u8;
        self.set_bit(lane, true);
        let head = self.heads.get(commit);
        if head == NONE || lane < head {
            self.next[l] = head;
            self.heads.insert(commit, lane);
        } else {
            let mut at = head;
            while self.next[at as usize] != NONE && self.next[at as usize] < lane {
                at = self.next[at as usize];
            }
            self.next[l] = self.next[at as usize];
            self.next[at as usize] = lane;
        }
    }

    /// Lays out the next row: the commit `id` with `parents`. Returns its column, its
    /// color and how many columns it touches; its lines go to `segments` if given (only
    /// those touching the first `drawn` columns).
    pub(crate) fn step(
        &mut self,
        id: u32,
        parents: &[u32],
        mut segments: Option<(&mut Vec<Segment>, u32)>,
    ) -> (u32, u32, u32) {
        let old_len = self.expects.len() as u32;
        let head = self.heads.get(id);
        let (column, color) = if head != NONE {
            (head, u32::from(self.colors[head as usize]))
        } else {
            let column = self.free_slot();
            (column, self.take_color())
        };
        let mut width = (column + 1).max(old_len);

        if let Some((segments, drawn)) = segments.as_mut() {
            let drawn = *drawn;
            for lane in 0..old_len.min(drawn) {
                let expects = self.expects[lane as usize];
                if expects == NONE {
                    continue;
                }
                let to = if expects == id {
                    (column, Anchor::Center)
                } else {
                    (lane, Anchor::Bottom)
                };
                segments.push(Segment {
                    from: (lane, Anchor::Top),
                    to,
                    color: u32::from(self.colors[lane as usize]),
                });
            }
            if column < drawn {
                let mut lane = head;
                while lane != NONE {
                    if lane >= drawn {
                        segments.push(Segment {
                            from: (lane, Anchor::Top),
                            to: (column, Anchor::Center),
                            color: u32::from(self.colors[lane as usize]),
                        });
                    }
                    lane = self.next[lane as usize];
                }
            }
        }
        // The lanes that led here end in the dot.
        if head != NONE {
            let mut lane = head;
            while lane != NONE {
                let l = lane as usize;
                self.expects[l] = NONE;
                self.set_bit(lane, false);
                lane = std::mem::replace(&mut self.next[l], NONE);
            }
            self.heads.remove(id);
        }

        for (index, &parent) in parents.iter().enumerate() {
            let (target, lane_color) = if index == 0 {
                // The first parent continues in the commit's own column...
                if column as usize >= self.expects.len() {
                    let len = column as usize + 1;
                    self.expects.resize(len, NONE);
                    self.colors.resize(len, 0);
                    self.next.resize(len, NONE);
                }
                self.open(column, parent, color);
                (column, color)
            } else {
                let existing = self.heads.get(parent);
                if existing != NONE {
                    // ...other parents join a lane already heading there...
                    (existing, u32::from(self.colors[existing as usize]))
                } else {
                    // ...or open a new one.
                    let target = self.free_slot();
                    let lane_color = self.take_color();
                    self.open(target, parent, lane_color);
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
                    color: if index == 0 { color } else { lane_color },
                });
            }
        }

        while self.expects.last() == Some(&NONE) {
            self.expects.pop();
            self.colors.pop();
            self.next.pop();
        }
        (column, color, width)
    }

    /// Lays out the next row with its lines.
    pub(crate) fn row(&mut self, id: u32, parents: &[u32], drawn: u32) -> GraphRow {
        let mut segments = Vec::new();
        let (column, color, _) = self.step(id, parents, Some((&mut segments, drawn)));
        GraphRow {
            column,
            color,
            segments,
            is_merge: parents.len() > 1,
        }
    }

    fn same_as(&self, saved: &Checkpoints, ix: usize) -> bool {
        let (expects, colors, next_color) = saved.state(ix);
        self.next_color == next_color && self.expects == expects && self.colors == colors
    }

    fn restore(&mut self, saved: &Checkpoints, ix: usize) {
        let (expects, colors, next_color) = saved.state(ix);
        self.expects.clear();
        self.expects.extend_from_slice(expects);
        self.colors.clear();
        self.colors.extend_from_slice(colors);
        self.next.clear();
        self.next.resize(expects.len(), NONE);
        self.occupied.clear();
        self.occupied.resize(expects.len().div_ceil(64), 0);
        self.heads.clear();
        self.next_color = next_color;
        // Highest lane first, so every lane goes in front of its chain.
        for lane in (0..expects.len()).rev() {
            let commit = expects[lane];
            if commit == NONE {
                continue;
            }
            self.set_bit(lane as u32, true);
            self.next[lane] = self.heads.get(commit);
            self.heads.insert(commit, lane as u32);
        }
    }
}

/// Copies of the [`Lanes`] before some rows, packed into a few arrays.
#[derive(Debug, Clone, Default)]
pub(crate) struct Checkpoints {
    /// The row each copy is taken before, ascending; the first is row 0.
    pub(crate) rows: Vec<u32>,
    /// Copy `i`'s lanes are `expects[start[i]..start[i + 1]]`.
    pub(crate) start: Vec<u32>,
    pub(crate) expects: Vec<u32>,
    pub(crate) colors: Vec<u8>,
    pub(crate) next_color: Vec<u8>,
    /// The widest of the rows from copy `i` up to the next copy (or the last row).
    pub(crate) widths: Vec<u32>,
}

impl Checkpoints {
    fn state(&self, ix: usize) -> (&[u32], &[u8], u32) {
        let range = self.start[ix] as usize..self.start[ix + 1] as usize;
        (
            &self.expects[range.clone()],
            &self.colors[range],
            u32::from(self.next_color[ix]),
        )
    }

    fn push(&mut self, row: u32, lanes: &Lanes) {
        if self.start.is_empty() {
            self.start.push(0);
        }
        self.rows.push(row);
        self.expects.extend_from_slice(&lanes.expects);
        self.colors.extend_from_slice(&lanes.colors);
        self.start.push(self.expects.len() as u32);
        self.next_color.push(lanes.next_color as u8);
        self.widths.push(0);
    }

    /// Copies copy `ix` of `other`, its row moved by `shift`.
    fn push_from(&mut self, other: &Checkpoints, ix: usize, shift: i64) {
        if self.start.is_empty() {
            self.start.push(0);
        }
        let (expects, colors, next_color) = other.state(ix);
        self.rows.push((i64::from(other.rows[ix]) + shift) as u32);
        self.expects.extend_from_slice(expects);
        self.colors.extend_from_slice(colors);
        self.start.push(self.expects.len() as u32);
        self.next_color.push(next_color as u8);
        self.widths.push(other.widths[ix]);
    }

    fn widen(&mut self, width: u32) {
        if let Some(last) = self.widths.last_mut() {
            *last = (*last).max(width);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn write(&self, w: &mut crate::cache::Writer) {
        w.u32s(&self.rows);
        w.u32s(&self.start);
        w.u32s(&self.expects);
        w.bytes(&self.colors);
        w.bytes(&self.next_color);
        w.u32s(&self.widths);
    }

    /// Reads what [`Checkpoints::write`] saved for a layout of `rows` rows over `nodes`
    /// nodes, checking that it is consistent.
    pub(crate) fn read(
        r: &mut crate::cache::Reader<'_>,
        rows: usize,
        nodes: usize,
        palette: u32,
    ) -> tenon_model::Result<Self> {
        let saved = Self {
            rows: r.u32s()?,
            start: r.u32s()?,
            expects: r.u32s()?,
            colors: r.bytes()?.to_vec(),
            next_color: r.bytes()?.to_vec(),
            widths: r.u32s()?,
        };
        let k = saved.rows.len();
        let ok = k > 0
            && saved.rows[0] == 0
            && saved.rows.windows(2).all(|w| w[0] < w[1])
            && saved
                .rows
                .last()
                .is_some_and(|&last| (last as usize) < rows.max(1))
            && saved.start.len() == k + 1
            && saved.start.first() == Some(&0)
            && saved.start.windows(2).all(|w| w[0] <= w[1])
            && saved.start.last().map(|&l| l as usize) == Some(saved.expects.len())
            && saved.colors.len() == saved.expects.len()
            && saved.next_color.len() == k
            && saved.widths.len() == k
            && saved
                .expects
                .iter()
                .all(|&e| e == NONE || (e as usize) < nodes)
            && saved.colors.iter().all(|&c| u32::from(c) < palette)
            && saved.next_color.iter().all(|&c| u32::from(c) < palette);
        if ok {
            Ok(saved)
        } else {
            Err(tenon_model::Error::internal(
                "the graph cache file is damaged",
            ))
        }
    }

    /// The widest row.
    pub(crate) fn max_width(&self) -> u32 {
        self.widths.iter().copied().max().unwrap_or(0)
    }

    /// The copy at or before `row`.
    fn before(&self, row: u32) -> usize {
        self.rows.partition_point(|&r| r <= row).saturating_sub(1)
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        (self.rows.capacity()
            + self.start.capacity()
            + self.expects.capacity()
            + self.widths.capacity())
            * 4
            + self.colors.capacity()
            + self.next_color.capacity()
    }
}

/// Lays out rows from scratch, a stretch at a time, keeping a copy of the lane state
/// every `every` rows.
pub(crate) struct Builder {
    saved: Checkpoints,
    lanes: Lanes,
    row: u32,
    every: u32,
}

impl Builder {
    pub(crate) fn new(palette: u32, every: u32) -> Self {
        Self {
            saved: Checkpoints::default(),
            lanes: Lanes::new(palette),
            row: 0,
            every: every.max(1),
        }
    }

    /// Lays out the next rows.
    pub(crate) fn push<'a>(&mut self, rows: &[u32], parents: impl Fn(u32) -> &'a [u32]) {
        for &node in rows {
            if self.row.is_multiple_of(self.every) {
                self.saved.push(self.row, &self.lanes);
            }
            let (_, _, width) = self.lanes.step(node, parents(node), None);
            self.saved.widen(width);
            self.row += 1;
        }
    }

    pub(crate) fn finish(mut self) -> Checkpoints {
        if self.saved.len() == 0 {
            self.saved.push(0, &self.lanes);
        }
        self.saved
    }
}

/// How a layout changed in [`relay_out`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Relaid {
    /// The first row laid out again.
    pub(crate) from: usize,
    /// How many rows were laid out again before the state matched the old layout's (or
    /// the rows ran out).
    pub(crate) rows: usize,
    /// Whether the old layout's copies were reused for the rest.
    pub(crate) converged: bool,
}

/// The layout of `new` given the layout `old_saved` of `old`: keeps what the common start
/// decides, lays out again from the first changed row, and as soon as the state before a
/// row of the common end equals the old state before the same commit, reuses the old
/// copies from there (moved by the difference in length): the same state and the same
/// remaining rows give the same layout.
pub(crate) fn relay_out<'a>(
    old: &[u32],
    old_saved: &Checkpoints,
    new: &[u32],
    parents: impl Fn(u32) -> &'a [u32],
    palette: u32,
    every: u32,
) -> (Checkpoints, Relaid) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
        .min(old.len() - prefix.min(old.len()))
        .min(new.len() - prefix);
    if prefix == old.len() && prefix == new.len() {
        return (
            old_saved.clone(),
            Relaid {
                from: new.len(),
                rows: 0,
                converged: true,
            },
        );
    }
    let shift = new.len() as i64 - old.len() as i64;
    let tail_start = new.len() - suffix;

    // Keep the copies that only depend on the common start.
    let keep = old_saved.before(prefix as u32);
    let mut saved = Checkpoints::default();
    for ix in 0..=keep.min(old_saved.len().saturating_sub(1)) {
        if ix < old_saved.len() {
            saved.push_from(old_saved, ix, 0);
        }
    }
    let mut lanes = Lanes::new(palette);
    let start = if old_saved.len() == 0 {
        saved.push(0, &lanes);
        0
    } else {
        lanes.restore(old_saved, keep);
        old_saved.rows[keep] as usize
    };
    // The kept copy's width is for rows that may have changed.
    if let Some(last) = saved.widths.last_mut() {
        *last = 0;
    }
    let mut last_saved = start;
    // The old copy to compare against next.
    let mut old_ix = old_saved.before((tail_start as i64 - shift).max(0) as u32);
    let mut relaid = Relaid {
        from: start,
        rows: 0,
        converged: false,
    };
    for (row, &node) in new.iter().enumerate().skip(start) {
        if row >= tail_start && row > start {
            let old_row = row as i64 - shift;
            while old_ix < old_saved.len() && i64::from(old_saved.rows[old_ix]) < old_row {
                old_ix += 1;
            }
            if old_ix < old_saved.len()
                && i64::from(old_saved.rows[old_ix]) == old_row
                && lanes.same_as(old_saved, old_ix)
            {
                for ix in old_ix..old_saved.len() {
                    saved.push_from(old_saved, ix, shift);
                }
                relaid.converged = true;
                return (saved, relaid);
            }
        }
        if row > start && row - last_saved >= every as usize {
            saved.push(row as u32, &lanes);
            last_saved = row;
        }
        let (_, _, width) = lanes.step(node, parents(node), None);
        saved.widen(width);
        relaid.rows += 1;
    }
    (saved, relaid)
}

/// Rows `range` of `order` with their lines, laid out from the copy before them.
pub(crate) fn rows<'a>(
    order: &[u32],
    saved: &Checkpoints,
    parents: impl Fn(u32) -> &'a [u32],
    palette: u32,
    range: std::ops::Range<usize>,
    drawn: u32,
) -> Vec<GraphRow> {
    let end = range.end.min(order.len());
    let start = range.start.min(end);
    if start == end || saved.len() == 0 {
        return Vec::new();
    }
    let mut lanes = Lanes::new(palette);
    let ix = saved.before(start as u32);
    lanes.restore(saved, ix);
    for &node in &order[saved.rows[ix] as usize..start] {
        lanes.step(node, parents(node), None);
    }
    order[start..end]
        .iter()
        .map(|&node| lanes.row(node, parents(node), drawn))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_map_survives_churn() {
        let mut map = HeadMap::new();
        let mut reference = std::collections::HashMap::new();
        let mut x: u64 = 7;
        for _ in 0..200_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let key = (x % 997) as u32;
            if x.is_multiple_of(3) {
                map.remove(key);
                reference.remove(&key);
            } else {
                map.insert(key, (x % 50) as u32);
                reference.insert(key, (x % 50) as u32);
            }
            assert_eq!(map.len, reference.len());
        }
        for key in 0..1000 {
            assert_eq!(map.get(key), reference.get(&key).copied().unwrap_or(NONE));
        }
    }
}
