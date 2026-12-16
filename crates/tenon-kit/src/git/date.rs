//! `DateText`: a commit's date, short in the list and in full in a tooltip, worded by the
//! app through a formatter (the kit has no i18n). The calendar arithmetic is here and
//! tested; only the words come from the app.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

/// How dates are written: 2026-08-02, 02.08.2026, 02/08/2026 or 08/02/2026.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DateStyle {
    #[default]
    Iso,
    DayMonthYear,
    DayMonthYearSlash,
    MonthDayYear,
}

impl DateStyle {
    pub const ALL: [DateStyle; 4] = [
        DateStyle::Iso,
        DateStyle::DayMonthYear,
        DateStyle::DayMonthYearSlash,
        DateStyle::MonthDayYear,
    ];
}

/// How times are written: 14:25 or 2:25 PM.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ClockStyle {
    #[default]
    TwentyFourHour,
    TwelveHour,
}

impl ClockStyle {
    pub const ALL: [ClockStyle; 2] = [ClockStyle::TwentyFourHour, ClockStyle::TwelveHour];
}

/// A point in time as git records it: Unix seconds and the signer's offset from UTC in
/// seconds. Days and times are counted in the signer's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub time: i64,
    pub offset: i32,
}

impl Moment {
    pub fn new(time: i64, offset: i32) -> Self {
        Self { time, offset }
    }

    fn local(self) -> i64 {
        self.time + i64::from(self.offset)
    }

    /// Days since 1970-01-01 in the signer's time zone.
    pub fn day(self) -> i64 {
        self.local().div_euclid(86_400)
    }

    /// `(year, month, day)` in the signer's time zone.
    pub fn civil(self) -> (i64, u32, u32) {
        civil_from_days(self.day())
    }

    /// `(hour, minute)` in the signer's time zone.
    pub fn clock(self) -> (u32, u32) {
        let seconds = self.local().rem_euclid(86_400);
        ((seconds / 3600) as u32, (seconds % 3600 / 60) as u32)
    }

    /// The date in `style`: `2026-08-02`.
    pub fn date_text(self, style: DateStyle) -> String {
        let (year, month, day) = self.civil();
        match style {
            DateStyle::Iso => format!("{year:04}-{month:02}-{day:02}"),
            DateStyle::DayMonthYear => format!("{day:02}.{month:02}.{year:04}"),
            DateStyle::DayMonthYearSlash => format!("{day:02}/{month:02}/{year:04}"),
            DateStyle::MonthDayYear => format!("{month:02}/{day:02}/{year:04}"),
        }
    }

    /// The time in `clock`: `14:25`, or `2:25` and whether it is after noon for the app to
    /// add its words for AM and PM.
    pub fn time_text(self, clock: ClockStyle) -> (String, Option<bool>) {
        let (hour, minute) = self.clock();
        match clock {
            ClockStyle::TwentyFourHour => (format!("{hour:02}:{minute:02}"), None),
            ClockStyle::TwelveHour => {
                let shown = match hour % 12 {
                    0 => 12,
                    hour => hour,
                };
                (format!("{shown}:{minute:02}"), Some(hour >= 12))
            }
        }
    }

    /// The offset as `+0200`.
    pub fn offset_text(self) -> String {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let minutes = self.offset.unsigned_abs() / 60;
        format!("{sign}{:02}{:02}", minutes / 60, minutes % 60)
    }

    /// Which short form the commit list uses for this moment at `now` (Unix seconds).
    pub fn short_form(self, now: i64) -> ShortForm {
        let today = (now + i64::from(self.offset)).div_euclid(86_400);
        let day = self.day();
        if day == today {
            ShortForm::Today
        } else if day == today - 1 {
            ShortForm::Yesterday
        } else if day < today && self.civil().0 == civil_from_days(today).0 {
            ShortForm::ThisYear
        } else {
            ShortForm::Older
        }
    }
}

/// The short date's form: "Today 14:25", "Yesterday 09:10", "Dec 11", then the full date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortForm {
    Today,
    Yesterday,
    /// Earlier this year: day and month.
    ThisYear,
    /// Before this year, or in the future: the full date.
    Older,
}

/// How long ago something happened, in the largest whole unit, for "3 days ago".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    JustNow,
    Minutes(u64),
    Hours(u64),
    Days(u64),
    Months(u64),
    Years(u64),
}

/// The age of `time` at `now` (both Unix seconds); times in the future are "just now".
pub fn age(time: i64, now: i64) -> Age {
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

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

/// Which text a [`DateFormatter`] is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateForm {
    /// The list's short form at `now`.
    Short { now: i64, form: ShortForm },
    /// The full date and time (the tooltip).
    Full,
    /// The age at `now` ("3 days ago").
    Relative { now: i64, age: Age },
}

/// Words a moment in the app's language: the [`DateForm`] says which text, the
/// [`Moment`]'s helpers give the numbers.
pub type DateFormatter = Rc<dyn Fn(Moment, DateForm) -> SharedString>;

/// What [`DateText`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateMode {
    /// The short form ("Today 14:25"), right aligned in a list column.
    #[default]
    Short,
    /// The age ("3 days ago").
    Relative,
    /// The full date.
    Full,
}

/// A date in the muted color with the full date in a tooltip, worded by the app's
/// [`DateFormatter`].
#[derive(IntoElement)]
pub struct DateText {
    id: ElementId,
    moment: Moment,
    now: i64,
    mode: DateMode,
    format: DateFormatter,
    tooltip: bool,
}

impl DateText {
    /// The date of `moment` as seen at `now` (Unix seconds).
    pub fn new(
        id: impl Into<ElementId>,
        moment: Moment,
        now: i64,
        format: impl Fn(Moment, DateForm) -> SharedString + 'static,
    ) -> Self {
        Self::with_formatter(id, moment, now, Rc::new(format))
    }

    /// Like [`DateText::new`] with a shared formatter, for a list's rows.
    pub fn with_formatter(
        id: impl Into<ElementId>,
        moment: Moment,
        now: i64,
        format: DateFormatter,
    ) -> Self {
        Self {
            id: id.into(),
            moment,
            now,
            mode: DateMode::default(),
            format,
            tooltip: true,
        }
    }

    pub fn mode(mut self, mode: DateMode) -> Self {
        self.mode = mode;
        self
    }

    /// Whether the full date shows on hover (on by default; off in [`DateMode::Full`]).
    pub fn tooltip(mut self, tooltip: bool) -> Self {
        self.tooltip = tooltip;
        self
    }

    /// The text shown, without drawing it.
    pub fn text(&self) -> SharedString {
        let form = match self.mode {
            DateMode::Short => DateForm::Short {
                now: self.now,
                form: self.moment.short_form(self.now),
            },
            DateMode::Relative => DateForm::Relative {
                now: self.now,
                age: age(self.moment.time, self.now),
            },
            DateMode::Full => DateForm::Full,
        };
        (self.format)(self.moment, form)
    }
}

impl RenderOnce for DateText {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = self.text();
        let tooltip = (self.tooltip && self.mode != DateMode::Full)
            .then(|| (self.format)(self.moment, DateForm::Full));
        div()
            .id(self.id)
            .truncate()
            .text_color(cx.theme().muted_foreground)
            .when_some(tooltip, |this, full| {
                this.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
            })
            .child(text)
    }
}

/// An English formatter for the gallery and tests: "Today 14:25", "Dec 11", ISO dates.
pub fn english_formatter(date: DateStyle, clock: ClockStyle) -> DateFormatter {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    Rc::new(move |moment: Moment, form: DateForm| {
        let time = || {
            let (text, pm) = moment.time_text(clock);
            match pm {
                Some(true) => format!("{text} PM"),
                Some(false) => format!("{text} AM"),
                None => text,
            }
        };
        let text = match form {
            DateForm::Short { form, .. } => match form {
                ShortForm::Today => format!("Today {}", time()),
                ShortForm::Yesterday => format!("Yesterday {}", time()),
                ShortForm::ThisYear => {
                    let (_, month, day) = moment.civil();
                    let name = MONTHS.get(month as usize - 1).copied().unwrap_or("");
                    format!("{name} {day}")
                }
                ShortForm::Older => moment.date_text(date),
            },
            DateForm::Full => format!(
                "{} {} {}",
                moment.date_text(date),
                time(),
                moment.offset_text()
            ),
            DateForm::Relative { age, .. } => match age {
                Age::JustNow => "just now".to_owned(),
                Age::Minutes(n) => format!("{n} min ago"),
                Age::Hours(n) => format!("{n} h ago"),
                Age::Days(n) => format!("{n} days ago"),
                Age::Months(n) => format!("{n} months ago"),
                Age::Years(n) => format!("{n} years ago"),
            },
        };
        text.into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-08-02 14:25:00 UTC.
    const AUG_2: i64 = 1_785_680_700;

    #[test]
    fn calendar_dates_and_times() {
        let moment = Moment::new(AUG_2, 0);
        assert_eq!(moment.civil(), (2026, 8, 2));
        assert_eq!(moment.clock(), (14, 25));
        assert_eq!(moment.date_text(DateStyle::Iso), "2026-08-02");
        assert_eq!(moment.date_text(DateStyle::DayMonthYear), "02.08.2026");
        assert_eq!(moment.date_text(DateStyle::DayMonthYearSlash), "02/08/2026");
        assert_eq!(moment.date_text(DateStyle::MonthDayYear), "08/02/2026");
        assert_eq!(
            moment.time_text(ClockStyle::TwentyFourHour),
            ("14:25".to_owned(), None)
        );
        assert_eq!(
            moment.time_text(ClockStyle::TwelveHour),
            ("2:25".to_owned(), Some(true))
        );
        assert_eq!(
            Moment::new(AUG_2 - 14 * 3600, 0).time_text(ClockStyle::TwelveHour),
            ("12:25".to_owned(), Some(false))
        );
        // Three hours east: still the same day, later in it.
        let east = Moment::new(AUG_2, 3 * 3600);
        assert_eq!(east.clock(), (17, 25));
        assert_eq!(east.offset_text(), "+0300");
        assert_eq!(Moment::new(0, -5400).offset_text(), "-0130");
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }

    #[test]
    fn short_forms_count_days_in_the_signers_zone() {
        let now = AUG_2 + 3600;
        assert_eq!(Moment::new(AUG_2, 0).short_form(now), ShortForm::Today);
        assert_eq!(
            Moment::new(AUG_2 - 86_400, 0).short_form(now),
            ShortForm::Yesterday
        );
        assert_eq!(
            Moment::new(AUG_2 - 30 * 86_400, 0).short_form(now),
            ShortForm::ThisYear
        );
        assert_eq!(
            Moment::new(AUG_2 - 365 * 86_400, 0).short_form(now),
            ShortForm::Older
        );
        assert_eq!(
            Moment::new(AUG_2 + 3 * 86_400, 0).short_form(now),
            ShortForm::Older
        );
    }

    #[test]
    fn ages_use_the_largest_unit() {
        assert_eq!(age(100, 100), Age::JustNow);
        assert_eq!(age(200, 100), Age::JustNow);
        assert_eq!(age(0, 59), Age::JustNow);
        assert_eq!(age(0, 120), Age::Minutes(2));
        assert_eq!(age(0, 7200), Age::Hours(2));
        assert_eq!(age(0, 3 * 86_400), Age::Days(3));
        assert_eq!(age(0, 60 * 86_400), Age::Months(2));
        assert_eq!(age(0, 800 * 86_400), Age::Years(2));
    }

    #[test]
    fn the_english_formatter_words_every_form() {
        let format = english_formatter(DateStyle::Iso, ClockStyle::TwentyFourHour);
        let moment = Moment::new(AUG_2, 0);
        let now = AUG_2 + 60;
        assert_eq!(
            format(
                moment,
                DateForm::Short {
                    now,
                    form: moment.short_form(now)
                }
            ),
            "Today 14:25"
        );
        assert_eq!(format(moment, DateForm::Full), "2026-08-02 14:25 +0000");
        let july = Moment::new(AUG_2 - 22 * 86_400, 0);
        assert_eq!(
            format(
                july,
                DateForm::Short {
                    now,
                    form: july.short_form(now)
                }
            ),
            "Jul 11"
        );
    }
}
