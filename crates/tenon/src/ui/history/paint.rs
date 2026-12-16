//! What History's rows are drawn from: the app's lane layout and ref labels turned into the
//! kit's [`GraphLanes`] and [`RefLabel`]s, and the dates worded through [`crate::commits`].

use std::rc::Rc;

use gpui_kit::{App, ElementId, SharedString, Window};
use tenon_kit::git::{
    DateForm, DateFormatter, GraphAnchor, GraphLanes, GraphSegment, Moment, RefBadges, RefKind,
    RefLabel,
};
use tenon_model::Signature;

use crate::commits;
use crate::graph::{Anchor, GraphRow};
use crate::i18n::fl;

/// Checks out a ref by name; a double click on a badge calls it.
pub(super) type CheckoutRef = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// One row of the app's lane layout as the kit's lanes, unchanged.
pub(super) fn lanes(row: GraphRow) -> GraphLanes {
    let anchor = |anchor: Anchor| match anchor {
        Anchor::Top => GraphAnchor::Top,
        Anchor::Center => GraphAnchor::Center,
        Anchor::Bottom => GraphAnchor::Bottom,
    };
    GraphLanes {
        column: row.column,
        color: row.color,
        segments: row
            .segments
            .into_iter()
            .map(|segment| {
                GraphSegment::new(
                    (segment.from.0, anchor(segment.from.1)),
                    (segment.to.0, anchor(segment.to.1)),
                    segment.color,
                )
            })
            .collect(),
        is_merge: row.is_merge,
    }
}

/// A commit's ref labels as the kit's.
pub(super) fn ref_labels(labels: &[commits::RefLabel]) -> Vec<RefLabel> {
    labels
        .iter()
        .map(|label| {
            let kind = match label.kind {
                commits::RefKind::Head => RefKind::Head,
                commits::RefKind::Branch => RefKind::Branch,
                commits::RefKind::Remote => RefKind::Remote,
                commits::RefKind::Tag => RefKind::Tag,
                commits::RefKind::Stash => RefKind::Stash,
            };
            let mut kit = RefLabel::new(kind, label.name.clone()).local_only(label.local_only);
            if let Some(remote) = &label.in_sync_remote {
                kit = kit.in_sync_remote(remote.clone());
            }
            kit
        })
        .collect()
}

/// The badges for a commit's refs: at most `max`, then `+N`. With `checkout`, a double
/// click on a branch, remote branch or tag badge checks it out; `id` keeps the badges'
/// element ids apart (the commit, plus where the badges are).
pub(super) fn ref_badges(
    id: impl Into<ElementId>,
    labels: &[commits::RefLabel],
    max: usize,
    checkout: Option<CheckoutRef>,
) -> RefBadges {
    let badges = RefBadges::new(id, ref_labels(labels))
        .max(max)
        .more_label(|count| fl!("history-more-refs", count = count).into());
    match checkout {
        // The second click checks out this ref instead of the row's default; the first
        // still selects the row.
        Some(checkout) => badges.on_double_click(move |label, window, cx| {
            checkout(label.name.to_string(), window, cx);
        }),
        None => badges,
    }
}

/// Dates in the commit list's wording ([`commits::short_date`], [`commits::format_date`]
/// and the card's ages), in the styles chosen in the preferences.
pub(super) fn date_formatter() -> DateFormatter {
    Rc::new(|moment: Moment, form: DateForm| {
        let signature = Signature {
            name: String::new(),
            email: String::new(),
            time: moment.time,
            offset: moment.offset,
        };
        let text = match form {
            DateForm::Short { now, .. } => commits::short_date(&signature, now),
            DateForm::Full => commits::format_date(&signature),
            DateForm::Relative { now, .. } => {
                super::card::age_text(commits::age(signature.time, now))
            }
        };
        SharedString::from(text)
    })
}

/// When `signature` was made, for a [`tenon_kit::git::DateText`].
pub(super) fn moment(signature: &Signature) -> Moment {
    Moment::new(signature.time, signature.offset)
}
