//! Repository tab groups: keeping a group's tabs next to each other and picking a color
//! for a new group. GPUI-free.

use crate::settings::LabelColor;

/// The order that puts each group's tabs together. A group stays where its first
/// member was, counting only tabs that were in it already: `newcomers[i]` marks a tab that
/// just joined its group, and newcomers go to the end of the group, so adding a tab from
/// elsewhere never moves the group. A group of newcomers only (a new one) gathers at its
/// first tab. Tabs keep their order within a group, and ungrouped tabs keep theirs.
/// `groups[i]` is the group of tab `i`; the result lists tab indices in their new order.
pub(crate) fn clustered<G: PartialEq>(groups: &[Option<G>], newcomers: &[bool]) -> Vec<usize> {
    let newcomer = |ix: usize| newcomers.get(ix).copied().unwrap_or(false);
    let mut order = Vec::with_capacity(groups.len());
    for (ix, group) in groups.iter().enumerate() {
        let Some(group) = group else {
            order.push(ix);
            continue;
        };
        let members: Vec<usize> = groups
            .iter()
            .enumerate()
            .filter(|(_, other)| other.as_ref() == Some(group))
            .map(|(member, _)| member)
            .collect();
        let anchor = members
            .iter()
            .copied()
            .find(|&member| !newcomer(member))
            .or(members.first().copied());
        if anchor == Some(ix) {
            order.extend(members.iter().copied().filter(|&member| !newcomer(member)));
            order.extend(members.iter().copied().filter(|&member| newcomer(member)));
        }
    }
    order
}

/// The order after moving the tabs in `block` (a group's tabs, or one tab) next to the tab
/// `to`, given each tab's group. Groups are never split: dropped on another group's tab,
/// the block crosses that group only when dropped on its far edge (its first tab moving
/// left, its last moving right) and otherwise stays on its own side of it; dropped on the
/// group's chip (`on_chip`) it always takes the group's place.
pub(crate) fn move_block<G: PartialEq>(
    groups: &[Option<G>],
    block: std::ops::Range<usize>,
    to: usize,
    on_chip: bool,
) -> Vec<usize> {
    let identity: Vec<usize> = (0..groups.len()).collect();
    if to >= groups.len() || block.contains(&to) || block.end > groups.len() {
        return identity;
    }
    let right = to > block.start;
    // The target: the tab, or its whole group.
    let (start, end) = match &groups[to] {
        Some(group) => {
            let same = |ix: &usize| groups[*ix].as_ref() == Some(group);
            let start = (0..=to).rev().take_while(same).last().unwrap_or(to);
            let end = (to..groups.len()).take_while(same).last().unwrap_or(to);
            (start, end)
        }
        None => (to, to),
    };
    let cross = on_chip || groups[to].is_none() || if right { to == end } else { to == start };
    // The tab the block lands right after (`None`: at the very start).
    let after = match (right, cross) {
        (true, true) => Some(end),
        (true, false) => start.checked_sub(1),
        (false, true) => start.checked_sub(1),
        (false, false) => Some(end),
    };
    let rest: Vec<usize> = identity
        .iter()
        .copied()
        .filter(|ix| !block.contains(ix))
        .collect();
    let at = match after {
        // Landing right after a tab of the block itself means staying where it is.
        Some(ix) if block.contains(&ix) => return identity,
        Some(ix) => rest.iter().position(|&r| r == ix).map_or(0, |p| p + 1),
        None => 0,
    };
    let mut order = rest;
    order.splice(at..at, block);
    order
}

/// The order after moving the tabs in `block` right before (or after) the tabs in
/// `target` (a group's tabs); the identity when the two overlap.
pub(crate) fn place_block(
    len: usize,
    block: std::ops::Range<usize>,
    target: std::ops::Range<usize>,
    before: bool,
) -> Vec<usize> {
    let identity: Vec<usize> = (0..len).collect();
    let overlap = block.start < target.end && target.start < block.end;
    if overlap || block.end > len || target.end > len || target.is_empty() {
        return identity;
    }
    let mut order: Vec<usize> = identity
        .iter()
        .copied()
        .filter(|ix| !block.contains(ix))
        .collect();
    let anchor = if before { target.start } else { target.end - 1 };
    let at = order
        .iter()
        .position(|&ix| ix == anchor)
        .map_or(0, |p| if before { p } else { p + 1 });
    order.splice(at..at, block);
    order
}

/// The color for a new group: the first one no other group uses, or, once all are taken,
/// the next one in turn.
pub(crate) fn free_color(used: &[LabelColor]) -> LabelColor {
    LabelColor::ALL
        .into_iter()
        .find(|color| !used.contains(color))
        .unwrap_or(LabelColor::ALL[used.len() % LabelColor::ALL.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_gather_at_their_first_tab() {
        let groups = [None, Some("a"), None, Some("b"), Some("a"), None, Some("b")];
        assert_eq!(clustered(&groups, &[]), vec![0, 1, 4, 2, 3, 6, 5]);
    }

    #[test]
    fn an_ordered_strip_stays_as_it_is() {
        let groups = [Some("a"), Some("a"), None, Some("b")];
        assert_eq!(clustered(&groups, &[]), vec![0, 1, 2, 3]);
        assert_eq!(clustered::<&str>(&[], &[]), Vec::<usize>::new());
    }

    #[test]
    fn a_tab_joining_a_group_moves_to_it() {
        // Tab 0 just joined group b, which is at 3..5: b stays, tab 0 goes to its end.
        let groups = [Some("b"), None, None, Some("b"), Some("b"), None];
        let newcomers = [true, false, false, false, false, false];
        assert_eq!(clustered(&groups, &newcomers), vec![1, 2, 3, 4, 0, 5]);
        // A new group of two newcomers gathers at its first tab.
        let groups = [None, Some("c"), None, Some("c")];
        let newcomers = [false, true, false, true];
        assert_eq!(clustered(&groups, &newcomers), vec![0, 1, 3, 2]);
    }

    // Tabs: 0 a, 1 a, 2 -, 3 b, 4 b, 5 -
    const STRIP: [Option<&str>; 6] = [Some("a"), Some("a"), None, Some("b"), Some("b"), None];

    #[test]
    fn a_group_crosses_another_only_at_its_far_edge() {
        // Group b moving left: onto a's last tab it stays right of a; onto a's first it
        // goes before a.
        assert_eq!(move_block(&STRIP, 3..5, 1, false), vec![0, 1, 3, 4, 2, 5]);
        assert_eq!(move_block(&STRIP, 3..5, 0, false), vec![3, 4, 0, 1, 2, 5]);
        // Group a moving right: onto b's first tab it stays left of b; onto b's last it
        // goes after b.
        assert_eq!(move_block(&STRIP, 0..2, 3, false), vec![2, 0, 1, 3, 4, 5]);
        assert_eq!(move_block(&STRIP, 0..2, 4, false), vec![2, 3, 4, 0, 1, 5]);
        // On a chip it takes that group's place.
        assert_eq!(move_block(&STRIP, 3..5, 0, true), vec![3, 4, 0, 1, 2, 5]);
        assert_eq!(move_block(&STRIP, 0..2, 3, true), vec![2, 3, 4, 0, 1, 5]);
    }

    #[test]
    fn an_ungrouped_tab_goes_between_groups() {
        // Tab 5 moving left onto b's first tab lands between the ungrouped 2 and b...
        assert_eq!(move_block(&STRIP, 5..6, 3, false), vec![0, 1, 2, 5, 3, 4]);
        // ...and tab 2 moving right onto b's last tab lands after b.
        assert_eq!(move_block(&STRIP, 2..3, 4, false), vec![0, 1, 3, 4, 2, 5]);
        // Next to an ungrouped tab it simply takes its place.
        assert_eq!(move_block(&STRIP, 5..6, 2, false), vec![0, 1, 5, 2, 3, 4]);
        // Onto its own block, nothing moves.
        assert_eq!(move_block(&STRIP, 0..2, 1, false), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn blocks_go_beside_a_group() {
        // Tab 5 right before group b, and right after group a.
        assert_eq!(place_block(6, 5..6, 3..5, true), vec![0, 1, 2, 5, 3, 4]);
        assert_eq!(place_block(6, 5..6, 0..2, false), vec![0, 1, 5, 2, 3, 4]);
        // Group a after group b; a block next to itself stays.
        assert_eq!(place_block(6, 0..2, 3..5, false), vec![2, 3, 4, 0, 1, 5]);
        assert_eq!(place_block(6, 0..2, 0..2, true), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn new_groups_take_unused_colors_first() {
        assert_eq!(free_color(&[]), LabelColor::Red);
        assert_eq!(
            free_color(&[LabelColor::Red, LabelColor::Yellow]),
            LabelColor::Orange
        );
        assert_eq!(free_color(&LabelColor::ALL), LabelColor::Red);
    }
}
