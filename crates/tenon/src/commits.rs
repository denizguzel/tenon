#![cfg_attr(not(gui), allow(dead_code))]

//! What the commit list shows next to every commit: ref labels and dates. GPUI-free.

use std::collections::HashMap;

use tenon_model::{BranchInfo, CommitId, Head, RefsSnapshot, Signature, TagInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RefKind {
    /// The checked-out branch, or `HEAD` itself when detached.
    Head,
    Branch,
    Remote,
    Tag,
    Stash,
}

/// One badge in the message column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefLabel {
    pub(crate) kind: RefKind,
    /// Short name: `main`, `origin/main`, `v1.0`, `stash@{0}`; `HEAD` when detached.
    pub(crate) name: String,
    /// The remote-tracking branch pointing at the same commit as this local branch, merged
    /// into the same badge (`origin/main`).
    pub(crate) in_sync_remote: Option<String>,
    /// A branch or tag no remote has ([`branch_on_remote`], [`tenon_model::TagInfo::on_remote`]).
    pub(crate) local_only: bool,
}

/// Whether a remote has local branch `branch`: its upstream still exists, or some remote
/// has a branch of its name.
pub(crate) fn branch_on_remote(branch: &BranchInfo, refs: &RefsSnapshot) -> bool {
    branch
        .upstream
        .as_ref()
        .is_some_and(|upstream| upstream.ahead.is_some())
        || refs.remote_branches.iter().any(|r| r.name == branch.name)
}

/// Whether tag `tag` is known to be on no remote; unknown (never asked) is not.
pub(crate) fn tag_local_only(tag: &TagInfo) -> bool {
    tag.on_remote == Some(false)
}

/// Commit id to its labels, in display order (HEAD, branches, remotes, tags, stashes).
pub(crate) type CommitRefs = HashMap<CommitId, Vec<RefLabel>>;

pub(crate) fn ref_labels(refs: &RefsSnapshot) -> CommitRefs {
    let mut map = CommitRefs::new();
    let mut merged_remotes: Vec<String> = Vec::new();
    let remote_target = |full: &str| {
        refs.remote_branches
            .iter()
            .find(|r| format!("{}/{}", r.remote, r.name) == full)
            .map(|r| &r.target)
    };

    if let (Head::Detached(_), Some(id)) = (&refs.head, &refs.head_commit) {
        map.entry(id.clone()).or_default().push(RefLabel {
            kind: RefKind::Head,
            name: "HEAD".to_owned(),
            in_sync_remote: None,
            local_only: false,
        });
    }
    for branch in &refs.branches {
        // The configured upstream first, then any remote branch of the same name.
        let upstream = branch.upstream.as_ref().map(|u| u.name.clone());
        let same_name = refs
            .remote_branches
            .iter()
            .filter(|r| r.name == branch.name)
            .map(|r| format!("{}/{}", r.remote, r.name));
        let in_sync_remote = upstream
            .into_iter()
            .chain(same_name)
            .find(|full| remote_target(full) == Some(&branch.target));
        if let Some(remote) = &in_sync_remote {
            merged_remotes.push(remote.clone());
        }
        map.entry(branch.target.clone())
            .or_default()
            .push(RefLabel {
                kind: if branch.is_head {
                    RefKind::Head
                } else {
                    RefKind::Branch
                },
                name: branch.name.clone(),
                in_sync_remote,
                local_only: !branch_on_remote(branch, refs),
            });
    }
    for remote in &refs.remote_branches {
        let full = format!("{}/{}", remote.remote, remote.name);
        if merged_remotes.contains(&full) {
            continue;
        }
        map.entry(remote.target.clone())
            .or_default()
            .push(RefLabel {
                kind: RefKind::Remote,
                name: full,
                in_sync_remote: None,
                local_only: false,
            });
    }
    for tag in &refs.tags {
        map.entry(tag.target.clone()).or_default().push(RefLabel {
            kind: RefKind::Tag,
            name: tag.name.clone(),
            in_sync_remote: None,
            local_only: tag_local_only(tag),
        });
    }
    for stash in &refs.stashes {
        map.entry(stash.id.clone()).or_default().push(RefLabel {
            kind: RefKind::Stash,
            name: format!("stash@{{{}}}", stash.index),
            in_sync_remote: None,
            local_only: false,
        });
    }
    for labels in map.values_mut() {
        labels.sort_by_key(|label| label.kind); // stable: names keep their sorted order
    }
    map
}

/// What a double click on a commit in the list checks out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DoubleClick {
    /// HEAD is already there.
    Nothing,
    /// A local branch at the commit.
    Branch(String),
    /// A remote branch (`origin/x`) with no local branch of its name: git makes one that
    /// tracks it.
    Remote(String),
    /// Only the commit itself, which detaches HEAD.
    Detached,
}

/// Picks what to check out for a commit with `labels` (see [`ref_labels`]); `local`
/// says whether a local branch of a name exists.
pub(crate) fn double_click(labels: &[RefLabel], local: impl Fn(&str) -> bool) -> DoubleClick {
    if labels.iter().any(|label| label.kind == RefKind::Head) {
        return DoubleClick::Nothing;
    }
    if let Some(branch) = labels.iter().find(|label| label.kind == RefKind::Branch) {
        return DoubleClick::Branch(branch.name.clone());
    }
    let remote = labels.iter().find(|label| {
        label.kind == RefKind::Remote
            && label
                .name
                .split_once('/')
                .is_some_and(|(_, short)| !local(short))
    });
    match remote {
        Some(remote) => DoubleClick::Remote(remote.name.clone()),
        None => DoubleClick::Detached,
    }
}

/// `text` as Markdown that renders as the text itself, line by line, so a commit message
/// can go into a (selectable) Markdown view: every ASCII punctuation character is escaped,
/// leading whitespace kept, and every line break is a hard one.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn literal_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for (ix, line) in text.lines().enumerate() {
        if ix > 0 {
            out.push_str("  \n");
        }
        let rest = line.trim_start_matches([' ', '\t']);
        for ch in line[..line.len() - rest.len()].chars() {
            let width = if ch == '\t' { 4 } else { 1 };
            out.extend(std::iter::repeat_n('\u{a0}', width));
        }
        for ch in rest.chars() {
            if ch.is_ascii_punctuation() {
                out.push('\\');
            }
            out.push(ch);
        }
    }
    out
}

/// `YYYY-MM-DD HH:MM` in the signer's own time zone; locale-neutral.
/// Where `query` occurs in `text`, ignoring case, as byte ranges into `text`; the
/// matches do not overlap. Empty for an empty query.
pub(crate) fn find_matches(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let needle: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        // Walk on while each character's lowercase form continues the needle.
        let (mut used, mut end) = (0, start);
        while used < needle.len() && end < chars.len() {
            let lower: Vec<char> = chars[end].1.to_lowercase().collect();
            if needle.get(used..used + lower.len()) != Some(&lower[..]) {
                break;
            }
            used += lower.len();
            end += 1;
        }
        if used == needle.len() {
            let to = chars.get(end).map_or(text.len(), |&(at, _)| at);
            found.push(chars[start].0..to);
            start = end;
        } else {
            start += 1;
        }
    }
    found
}

/// How dates are written (Preferences > Appearance).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DateStyle {
    /// 2026-08-02
    Iso,
    /// 02.08.2026
    DayMonthYear,
    /// 02/08/2026
    #[default]
    DayMonthYearSlash,
    /// 08/02/2026
    MonthDayYear,
}

impl DateStyle {
    pub(crate) const ALL: [DateStyle; 4] = [
        DateStyle::Iso,
        DateStyle::DayMonthYear,
        DateStyle::DayMonthYearSlash,
        DateStyle::MonthDayYear,
    ];
}

/// How times are written: 14:25 or 2:25 PM.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ClockStyle {
    #[default]
    TwentyFourHour,
    TwelveHour,
}

impl ClockStyle {
    pub(crate) const ALL: [ClockStyle; 2] = [ClockStyle::TwentyFourHour, ClockStyle::TwelveHour];
}

/// `value` with `separator` between groups of three digits: `1,509,847`.
pub(crate) fn group_digits(value: u64, separator: &str) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * separator.len());
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(digit);
    }
    out
}

/// The chosen styles, for [`format_date`]; set from the preferences.
static DATE_FORMAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn set_date_format(date: DateStyle, clock: ClockStyle) {
    let date = DateStyle::ALL.iter().position(|d| *d == date).unwrap_or(0);
    let clock = ClockStyle::ALL
        .iter()
        .position(|c| *c == clock)
        .unwrap_or(0);
    DATE_FORMAT.store(
        (date * 2 + clock) as u8,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The date and time of `signature` in its own time zone, in the chosen styles.
pub(crate) fn format_date(signature: &Signature) -> String {
    let (date, clock) = styles();
    format_date_as(signature, date, clock)
}

pub(crate) fn format_date_as(signature: &Signature, date: DateStyle, clock: ClockStyle) -> String {
    let local = signature.time + i64::from(signature.offset);
    let days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    format!("{} {}", day_as(days, date), time_as(seconds, clock))
}

/// The stored styles, for the short forms.
fn styles() -> (DateStyle, ClockStyle) {
    let stored = usize::from(DATE_FORMAT.load(std::sync::atomic::Ordering::Relaxed));
    let date = DateStyle::ALL.get(stored / 2).copied().unwrap_or_default();
    let clock = ClockStyle::ALL.get(stored % 2).copied().unwrap_or_default();
    (date, clock)
}

/// The commit list's short date at `now` (Unix seconds): "Today 14:25" and
/// "Yesterday 09:10", then "Dec 11" within the year and the full date before it. The
/// days are counted in the signer's time zone, like [`format_date`].
pub(crate) fn short_date(signature: &Signature, now: i64) -> String {
    let (date, clock) = styles();
    short_date_as(signature, now, date, clock)
}

pub(crate) fn short_date_as(
    signature: &Signature,
    now: i64,
    date: DateStyle,
    clock: ClockStyle,
) -> String {
    let offset = i64::from(signature.offset);
    let local = signature.time + offset;
    let (days, seconds) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let today = (now + offset).div_euclid(86_400);
    let time = time_as(seconds, clock);
    if days == today {
        return crate::i18n::fl!("date-today", time = time);
    }
    if days == today - 1 {
        return crate::i18n::fl!("date-yesterday", time = time);
    }
    let (year, month, day) = civil_from_days(days);
    if days < today && year == civil_from_days(today).0 {
        return crate::i18n::fl!("date-day-month", day = day, month = month);
    }
    day_as(days, date)
}

/// A day (since 1970-01-01) in `style`.
fn day_as(days: i64, style: DateStyle) -> String {
    let (year, month, day) = civil_from_days(days);
    match style {
        DateStyle::Iso => format!("{year:04}-{month:02}-{day:02}"),
        DateStyle::DayMonthYear => format!("{day:02}.{month:02}.{year:04}"),
        DateStyle::DayMonthYearSlash => format!("{day:02}/{month:02}/{year:04}"),
        DateStyle::MonthDayYear => format!("{month:02}/{day:02}/{year:04}"),
    }
}

/// A time of day (seconds since midnight) in `clock`.
fn time_as(seconds: i64, clock: ClockStyle) -> String {
    let (hour, minute) = (seconds / 3600, seconds % 3600 / 60);
    match clock {
        ClockStyle::TwentyFourHour => format!("{hour:02}:{minute:02}"),
        ClockStyle::TwelveHour => {
            let suffix = if hour < 12 {
                crate::i18n::fl!("time-am")
            } else {
                crate::i18n::fl!("time-pm")
            };
            let hour = match hour % 12 {
                0 => 12,
                hour => hour,
            };
            format!("{hour}:{minute:02} {suffix}")
        }
    }
}

/// A commit as text for the clipboard (Copy commit info), laid out like `git show -s`:
/// its id, author, date and the message indented by four spaces. Not localized, like
/// git's own output.
pub(crate) fn commit_info(id: &str, author: &Signature, message: &str) -> String {
    let date = format_date_as(author, DateStyle::Iso, ClockStyle::TwentyFourHour);
    let mut text = format!(
        "commit {id}\nAuthor: {} <{}>\nDate:   {date} {}\n\n",
        author.name,
        author.email,
        format_offset(author)
    );
    for line in message.trim_end().lines() {
        if !line.is_empty() {
            text.push_str("    ");
            text.push_str(line);
        }
        text.push('\n');
    }
    text
}

/// `+0200` style offset of a signature's time zone.
pub(crate) fn format_offset(signature: &Signature) -> String {
    let sign = if signature.offset < 0 { '-' } else { '+' };
    let minutes = signature.offset.unsigned_abs() / 60;
    format!("{sign}{:02}{:02}", minutes / 60, minutes % 60)
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (the inverse of `civil_from_days`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A sample time for the options of the date settings: the 28th of February of the year
/// `now` (Unix seconds) is in, at 14:30 UTC. The day is above 12, so day and month cannot
/// be mixed up.
pub(crate) fn sample_time(now: i64) -> i64 {
    let (year, _, _) = civil_from_days(now.div_euclid(86_400));
    days_from_civil(year, 2, 28) * 86_400 + 14 * 3600 + 30 * 60
}

/// How long ago something happened, in the largest whole unit, for "3 days ago".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Age {
    JustNow,
    Minutes(u64),
    Hours(u64),
    Days(u64),
    Months(u64),
    Years(u64),
}

/// The age of `time` at `now` (both Unix seconds); times in the future are "just now".
pub(crate) fn age(time: i64, now: i64) -> Age {
    let seconds = now.saturating_sub(time).max(0) as u64;
    let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
    match () {
        _ if minutes == 0 => Age::JustNow,
        _ if hours == 0 => Age::Minutes(minutes),
        _ if days == 0 => Age::Hours(hours),
        _ if days < 30 => Age::Days(days),
        _ if days < 365 => Age::Months(days / 30),
        _ => Age::Years(days / 365),
    }
}

/// `"2024-03"` for [`tenon_git::month_index`]-style months since January 1970.
pub(crate) fn month_label(month: i32) -> String {
    let year = 1970 + month.div_euclid(12);
    format!("{year:04}-{:02}", month.rem_euclid(12) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_markdown_escapes_everything_markdown_would_read() {
        assert_eq!(
            literal_markdown("- a *b* #1\n\n  1. <x>"),
            "\\- a \\*b\\* \\#1  \n  \n\u{a0}\u{a0}1\\. \\<x\\>"
        );
        assert_eq!(literal_markdown("\tx"), "\u{a0}\u{a0}\u{a0}\u{a0}x");
    }

    #[test]
    fn finds_matches_ignoring_case() {
        assert_eq!(find_matches("Fix the FIX", "fix"), vec![0..3, 8..11]);
        assert_eq!(find_matches("aaaa", "aa"), vec![0..2, 2..4]);
        assert!(find_matches("abc", "").is_empty());
        assert!(find_matches("abc", "abcd").is_empty());
        // Byte ranges stay on character boundaries.
        assert_eq!(find_matches("Çiçek ÇİÇEK", "çi"), vec![0..3]);
        assert_eq!(find_matches("ağaç Ağaç", "ĞA"), vec![1..4, 8..11]);
    }
    use tenon_model::{RemoteBranchInfo, RepoState, StashInfo, Upstream};

    fn id(name: &str) -> CommitId {
        CommitId(name.into())
    }

    fn snapshot() -> RefsSnapshot {
        RefsSnapshot {
            head: Head::Branch("main".into()),
            head_commit: Some(id("a")),
            branches: vec![
                BranchInfo {
                    name: "feature".into(),
                    target: id("b"),
                    is_head: false,
                    upstream: None,
                },
                BranchInfo {
                    name: "main".into(),
                    target: id("a"),
                    is_head: true,
                    upstream: Some(Upstream {
                        name: "origin/main".into(),
                        ahead: Some(0),
                        behind: Some(0),
                        rewritten: None,
                    }),
                },
            ],
            remote_branches: vec![
                RemoteBranchInfo {
                    remote: "origin".into(),
                    name: "feature".into(),
                    target: id("c"),
                },
                RemoteBranchInfo {
                    remote: "origin".into(),
                    name: "main".into(),
                    target: id("a"),
                },
            ],
            remotes: vec![],
            tags: vec![TagInfo {
                name: "v1".into(),
                target: id("a"),
                message: None,
                on_remote: None,
            }],
            stashes: vec![StashInfo {
                index: 0,
                id: id("s"),
                message: String::new(),
                time: 0,
            }],
            submodules: Vec::new(),
            worktrees: Vec::new(),
            state: RepoState::Clean,
            last_fetch: None,
        }
    }

    #[test]
    fn marks_branches_and_tags_no_remote_has() {
        let mut refs = snapshot();
        let local = |refs: &RefsSnapshot| {
            ref_labels(refs)
                .into_values()
                .flatten()
                .filter(|label| label.local_only)
                .map(|label| label.name)
                .collect::<Vec<_>>()
        };
        // `feature` has no upstream but origin has a branch of its name; tag unknown.
        assert!(local(&refs).is_empty());
        refs.remote_branches.retain(|r| r.name != "feature");
        refs.tags[0].on_remote = Some(false);
        let mut names = local(&refs);
        names.sort();
        assert_eq!(names, ["feature", "v1"]);
        // An upstream that is gone does not count.
        refs.branches[1].upstream = Some(Upstream {
            name: "origin/main".into(),
            ahead: None,
            behind: None,
            rewritten: None,
        });
        refs.remote_branches.clear();
        assert!(local(&refs).contains(&"main".to_owned()));
    }

    #[test]
    fn in_sync_remote_merges_into_the_local_label() {
        let map = ref_labels(&snapshot());
        let a = &map[&id("a")];
        assert_eq!(a.len(), 2, "origin/main is merged into main: {a:?}");
        assert_eq!(a[0].kind, RefKind::Head);
        assert_eq!(a[0].name, "main");
        assert_eq!(a[0].in_sync_remote.as_deref(), Some("origin/main"));
        assert_eq!(a[1].kind, RefKind::Tag);
    }

    #[test]
    fn diverged_remote_keeps_its_own_label() {
        let map = ref_labels(&snapshot());
        assert_eq!(map[&id("b")][0].in_sync_remote, None);
        assert_eq!(map[&id("c")][0].kind, RefKind::Remote);
        assert_eq!(map[&id("c")][0].name, "origin/feature");
        assert_eq!(map[&id("s")][0].name, "stash@{0}");
    }

    #[test]
    fn detached_head_gets_a_head_label() {
        let mut refs = snapshot();
        refs.head = Head::Detached("b".into());
        refs.head_commit = Some(id("b"));
        refs.branches[1].is_head = false;
        let map = ref_labels(&refs);
        assert_eq!(map[&id("b")][0].name, "HEAD");
        assert_eq!(map[&id("b")][0].kind, RefKind::Head);
    }

    #[test]
    fn dates_use_the_signers_offset() {
        let sig = |time, offset| Signature {
            name: String::new(),
            email: String::new(),
            time,
            offset,
        };
        assert_eq!(format_date(&sig(0, 0)), "1970-01-01 00:00");
        // 2024-02-29 23:30 UTC is already March 1st at +0300.
        assert_eq!(format_date(&sig(1_709_249_400, 0)), "2024-02-29 23:30");
        assert_eq!(
            format_date(&sig(1_709_249_400, 3 * 3600)),
            "2024-03-01 02:30"
        );
        assert_eq!(format_date(&sig(-1, 0)), "1969-12-31 23:59");
        let afternoon = sig(1_709_249_400 - 9 * 3600, 0);
        assert_eq!(
            format_date_as(&afternoon, DateStyle::DayMonthYear, ClockStyle::TwelveHour),
            "29.02.2024 2:30 PM"
        );
        assert_eq!(
            format_date_as(&sig(0, 0), DateStyle::MonthDayYear, ClockStyle::TwelveHour),
            "01/01/1970 12:00 AM"
        );
        assert_eq!(
            format_date_as(
                &sig(0, 0),
                DateStyle::DayMonthYearSlash,
                ClockStyle::TwentyFourHour
            ),
            "01/01/1970 00:00"
        );
        assert_eq!(format_offset(&sig(0, -(5 * 3600 + 1800))), "-0530");
        assert_eq!(format_offset(&sig(0, 3600)), "+0100");
    }

    #[test]
    fn digits_are_grouped_in_thousands() {
        assert_eq!(group_digits(0, ","), "0");
        assert_eq!(group_digits(999, ","), "999");
        assert_eq!(group_digits(1000, ","), "1,000");
        assert_eq!(group_digits(1_509_847, "."), "1.509.847");
        assert_eq!(group_digits(521_000, ","), "521,000");
    }

    #[test]
    fn short_dates_name_recent_days() {
        let sig = |time| Signature {
            name: String::new(),
            email: String::new(),
            time,
            offset: 0,
        };
        // 2024-02-29 23:30 UTC.
        let now = 1_709_249_400;
        let short =
            |time| short_date_as(&sig(time), now, DateStyle::Iso, ClockStyle::TwentyFourHour);
        assert_eq!(short(now - 3600), "Today 22:30");
        assert_eq!(short(now - 86_400), "Yesterday 23:30");
        assert_eq!(short(now - 30 * 86_400), "Jan 30");
        assert_eq!(short(now - 400 * 86_400), "2023-01-25");
        // A commit dated in the future keeps its full date.
        assert_eq!(short(now + 3 * 86_400), "2024-03-03");
    }

    #[test]
    fn ages_and_months() {
        use super::{Age, age, month_label};
        let now = 1_000_000_000;
        assert_eq!(age(now - 30, now), Age::JustNow);
        assert_eq!(age(now + 500, now), Age::JustNow);
        assert_eq!(age(now - 125, now), Age::Minutes(2));
        assert_eq!(age(now - 3 * 3600, now), Age::Hours(3));
        assert_eq!(age(now - 3 * 86_400, now), Age::Days(3));
        assert_eq!(age(now - 65 * 86_400, now), Age::Months(2));
        assert_eq!(age(now - 800 * 86_400, now), Age::Years(2));
        assert_eq!(month_label(0), "1970-01");
        assert_eq!(month_label(650), "2024-03");
        assert_eq!(month_label(-1), "1969-12");
    }

    #[test]
    fn commit_info_reads_like_git_show() {
        let author = Signature {
            name: "Ada".into(),
            email: "ada@example.com".into(),
            time: 1_765_455_900,
            offset: 3 * 3600,
        };
        assert_eq!(
            commit_info("abc123", &author, "Subject\n\nBody line\n"),
            "commit abc123\nAuthor: Ada <ada@example.com>\nDate:   2025-12-11 15:25 +0300\n\n    Subject\n\n    Body line\n"
        );
    }

    #[test]
    fn double_click_prefers_branches() {
        let label = |kind, name: &str| RefLabel {
            kind,
            name: name.to_owned(),
            in_sync_remote: None,
            local_only: false,
        };
        let no_local = |_: &str| false;
        assert_eq!(
            double_click(&[label(RefKind::Head, "main")], no_local),
            DoubleClick::Nothing
        );
        assert_eq!(
            double_click(&[label(RefKind::Head, "HEAD")], no_local),
            DoubleClick::Nothing
        );
        assert_eq!(
            double_click(
                &[
                    label(RefKind::Branch, "feature"),
                    label(RefKind::Remote, "origin/x")
                ],
                no_local
            ),
            DoubleClick::Branch("feature".into())
        );
        assert_eq!(
            double_click(&[label(RefKind::Remote, "origin/x")], no_local),
            DoubleClick::Remote("origin/x".into())
        );
        // A local `x` elsewhere: checking out origin/x would not make a branch.
        assert_eq!(
            double_click(&[label(RefKind::Remote, "origin/x")], |name| name == "x"),
            DoubleClick::Detached
        );
        assert_eq!(
            double_click(&[label(RefKind::Tag, "v1.0")], no_local),
            DoubleClick::Detached
        );
        assert_eq!(double_click(&[], no_local), DoubleClick::Detached);
    }

    #[test]
    fn the_sample_time_is_the_28th_of_february_of_this_year() {
        // 2026-12-16 12:00 UTC.
        let now = 1_797_422_400;
        let sample = sample_time(now);
        let signature = Signature {
            name: String::new(),
            email: String::new(),
            time: sample,
            offset: 0,
        };
        assert_eq!(
            format_date_as(
                &signature,
                DateStyle::DayMonthYearSlash,
                ClockStyle::TwentyFourHour
            ),
            "28/02/2026 14:30"
        );
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }
}
