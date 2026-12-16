//! Blame's column left of the code: the commit, author and date on the first line of each
//! run of lines from one commit, shading of the runs, and a bar showing the commit's age.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex, tooltip::Tooltip};
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::stroke;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Where a line stands in the runs of lines from one commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlameLine {
    /// The run's index, counting from the top.
    pub run: usize,
    /// The run's first line: the one that shows the commit.
    pub first: bool,
    /// Runs alternate between two backgrounds.
    pub shaded: bool,
}

/// Groups lines into runs of the same commit, one entry per line of `commits` (whatever
/// names a commit: an id, an index).
pub fn blame_runs<T: PartialEq>(commits: &[T]) -> Vec<BlameLine> {
    let mut run = 0;
    commits
        .iter()
        .enumerate()
        .map(|(ix, commit)| {
            let first = ix == 0 || commits[ix - 1] != *commit;
            if first && ix > 0 {
                run += 1;
            }
            BlameLine {
                run,
                first,
                shaded: run % 2 == 1,
            }
        })
        .collect()
}

/// How old a line's commit is among the file's commits, in four steps; the age bar gets
/// fainter with age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BlameAge {
    Newest,
    Recent,
    Older,
    Oldest,
}

impl BlameAge {
    pub const ALL: [BlameAge; 4] = [
        BlameAge::Newest,
        BlameAge::Recent,
        BlameAge::Older,
        BlameAge::Oldest,
    ];

    /// The step of a commit made at `time` between the file's `oldest` and `newest`
    /// commits (any unit, such as seconds since the epoch).
    pub fn of(time: i64, oldest: i64, newest: i64) -> Self {
        if newest <= oldest {
            return BlameAge::Newest;
        }
        let share = (newest - time.clamp(oldest, newest)) as f64 / (newest - oldest) as f64;
        match share {
            s if s < 0.25 => BlameAge::Newest,
            s if s < 0.5 => BlameAge::Recent,
            s if s < 0.75 => BlameAge::Older,
            _ => BlameAge::Oldest,
        }
    }

    fn tint(self) -> Tint {
        match self {
            BlameAge::Newest => Tint::Faded,
            BlameAge::Recent => Tint::Border,
            BlameAge::Older => Tint::Selected,
            BlameAge::Oldest => Tint::Hover,
        }
    }

    /// The age bar's color.
    pub fn color(self, cx: &App) -> Hsla {
        self.tint().of(cx.theme().muted_foreground)
    }
}

/// The background of a line of blamed code: every other run is shaded.
pub fn blame_line_background(line: BlameLine, cx: &App) -> Option<Hsla> {
    line.shaded.then(|| Tint::Surface.of(cx.theme().muted))
}

/// One line's cell in blame's column ([`super::tokens::BLAME_COLUMN`] wide, put in a
/// [`super::CodeLine::margin`]): on a run's first line the short hash, the author and the
/// date, muted `text_xs`; on the others only the age bar. The whole run is one target: a
/// click shows the commit, the tooltip has its subject.
#[derive(IntoElement)]
pub struct BlameCell {
    id: ElementId,
    hash: Option<SharedString>,
    author: Option<SharedString>,
    date: Option<SharedString>,
    uncommitted: Option<SharedString>,
    first: bool,
    age: Option<BlameAge>,
    selected: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl BlameCell {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            hash: None,
            author: None,
            date: None,
            uncommitted: None,
            first: true,
            age: None,
            selected: false,
            tooltip: None,
            on_click: None,
        }
    }

    /// The line's commit: its short hash, its author and date, as the caller formats them.
    pub fn commit(
        mut self,
        hash: impl Into<SharedString>,
        author: impl Into<SharedString>,
        date: impl Into<SharedString>,
    ) -> Self {
        self.hash = Some(hash.into());
        self.author = Some(author.into());
        self.date = Some(date.into());
        self
    }

    /// A line not committed yet: `label` ("Not committed yet") instead of a commit; not
    /// clickable.
    pub fn uncommitted(mut self, label: impl Into<SharedString>) -> Self {
        self.uncommitted = Some(label.into());
        self
    }

    /// Whether this is the first line of its run (see [`blame_runs`]).
    pub fn first(mut self, first: bool) -> Self {
        self.first = first;
        self
    }

    /// The commit's age, drawn as a bar at the left edge.
    pub fn age(mut self, age: BlameAge) -> Self {
        self.age = Some(age);
        self
    }

    /// The run of the commit shown elsewhere (selected in the history).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The tooltip: the commit's subject, author and date.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for BlameCell {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let age = self.age.map(|age| age.color(cx));
        let theme = cx.theme();
        let hover = theme.list_hover;
        let label = match (&self.uncommitted, &self.hash, &self.author) {
            (Some(label), _, _) => label.to_string(),
            (None, Some(hash), Some(author)) => format!("{hash} {author}"),
            _ => String::new(),
        };
        let clickable = self.uncommitted.is_none() && self.on_click.is_some();
        let text = self.first.then(|| match self.uncommitted {
            Some(label) => h_flex()
                .flex_1()
                .min_w_0()
                .child(div().min_w_0().truncate().child(label)),
            None => h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .children(self.hash.map(|hash| {
                    div()
                        .flex_none()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.foreground)
                        .child(hash)
                }))
                .child(div().flex_1().min_w_0().truncate().children(self.author))
                .children(self.date.map(|date| div().flex_none().child(date))),
        });
        h_flex()
            .id(self.id)
            .test_support()
            .role(if clickable { Role::Button } else { Role::Label })
            .aria_label(label)
            .relative()
            .size_full()
            .pl_2()
            .pr_2()
            .gap_2()
            .text_xs()
            .text_color(theme.muted_foreground)
            .border_r_1()
            .border_color(theme.border)
            .when(self.selected, |this| this.bg(theme.list_active))
            .when_some(age, |this, color| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(stroke::ACCENT)
                        .bg(color),
                )
            })
            .children(text)
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .when_some(self.on_click.filter(|_| clickable), |this, handler| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_runs() {
        let lines = blame_runs(&["a", "a", "b", "a", "a"]);
        let firsts: Vec<bool> = lines.iter().map(|line| line.first).collect();
        assert_eq!(firsts, [true, false, true, true, false]);
        let runs: Vec<usize> = lines.iter().map(|line| line.run).collect();
        assert_eq!(runs, [0, 0, 1, 2, 2]);
        assert!(!lines[0].shaded && lines[2].shaded && !lines[3].shaded);
        assert!(blame_runs::<u32>(&[]).is_empty());
    }

    #[test]
    fn ages_in_steps() {
        assert_eq!(BlameAge::of(100, 0, 100), BlameAge::Newest);
        assert_eq!(BlameAge::of(70, 0, 100), BlameAge::Recent);
        assert_eq!(BlameAge::of(40, 0, 100), BlameAge::Older);
        assert_eq!(BlameAge::of(0, 0, 100), BlameAge::Oldest);
        assert_eq!(BlameAge::of(-5, 0, 100), BlameAge::Oldest);
        assert_eq!(BlameAge::of(5, 5, 5), BlameAge::Newest);
    }

    #[test]
    fn older_is_fainter() {
        let alphas: Vec<f32> = BlameAge::ALL.iter().map(|age| age.tint().alpha()).collect();
        assert!(alphas.windows(2).all(|pair| pair[0] > pair[1]));
    }
}
