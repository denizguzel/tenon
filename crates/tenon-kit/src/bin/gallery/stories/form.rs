//! Stories of `tenon_kit::form`.

use gpui_kit::base::IndexPath;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::select::SelectState;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div, rems,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::form::{
    ActionSelect, AssistChips, AssistLine, AssistState, BranchField, CandidateList, CandidatePager,
    CheckRow, Choice, ChoiceWidth, CommitBox, FormGrid, FormRow, FormSection, LengthCounter,
    PathField, RadioGroup, RadioOption, SwitchRow, TextArea, TextInput, ValidationMessage,
    step_candidate,
};
use tenon_kit::foundations::Tone;
use tenon_kit::icons::Ph;
use tenon_kit::menu::{Menu, MenuItem};

use super::{Story, specimen, variants};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    TextInput,
    TextArea,
    Choice,
    Toggles,
    Radio,
    Path,
    Branch,
    Layout,
    CommitBox,
    Assist,
    Clone,
}

pub(crate) fn stories() -> Vec<Story> {
    macro_rules! story {
        ($id:literal, $title:literal, $page:expr) => {
            Story {
                id: $id,
                section: "Forms",
                title: $title,
                build: |window, cx| -> AnyView { cx.new(|cx| Lab::new($page, window, cx)).into() },
            }
        };
    }
    vec![
        story!("form.text-input", "Text input", Page::TextInput),
        story!("form.text-area", "Text area", Page::TextArea),
        story!("form.choice", "Choice (select)", Page::Choice),
        story!("form.toggles", "Check and switch rows", Page::Toggles),
        story!("form.radio", "Radio group", Page::Radio),
        story!("form.path-field", "Path field", Page::Path),
        story!("form.branch-field", "Branch field", Page::Branch),
        story!(
            "form.layout",
            "Rows, grid, section, validation",
            Page::Layout
        ),
        story!("form.commit-box", "Commit box", Page::CommitBox),
        story!("form.assist", "AI assist and action select", Page::Assist),
        story!("form.clone", "Clone dialog form", Page::Clone),
    ]
}

/// The states every page draws, made once.
struct Lab {
    page: Page,
    inputs: Vec<Entity<InputState>>,
    areas: Vec<Entity<TextareaState>>,
    choices: Vec<Entity<SelectState<Vec<SharedString>>>>,
    flags: [bool; 8],
    radio: usize,
    candidate: usize,
    action: usize,
}

const ACTIONS: [&str; 6] = ["pick", "reword", "edit", "squash", "fixup", "drop"];

impl Lab {
    fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |window: &mut Window, cx: &mut Context<Self>, value: &str, hint: &str| {
            let (value, hint) = (value.to_string(), hint.to_string());
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .placeholder(hint)
            })
        };
        let secret = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .default_value("hunter2")
        });
        let mut inputs = vec![
            input(window, cx, "", "Branch name"),
            input(window, cx, "feature/login", ""),
            input(window, cx, "main", ""),
            input(window, cx, "origin", ""),
            input(
                window,
                cx,
                "Add the login page and wire it to the session store",
                "",
            ),
            input(window, cx, "/home/user/projects", ""),
            input(window, cx, "https://example.com/team/repo.git", ""),
            input(window, cx, "repo", ""),
            input(window, cx, "", ""),
            input(
                window,
                cx,
                "Fix the crash when a rename and an edit meet",
                "",
            ),
            input(window, cx, "Locked value", ""),
            input(
                window,
                cx,
                "Fix the crash when a rename and an edit meet in the same file twice over",
                "",
            ),
        ];
        inputs.push(secret);
        // Own states for the prefix, disabled and error specimens: a state shared with another
        // field would take on its disabled look.
        inputs.push(input(window, cx, "feature/login", "")); // 13: prefix
        inputs.push(input(window, cx, "feature/login", "")); // 14: disabled
        inputs.push(input(window, cx, "main", "")); // 15: error
        inputs.push(input(window, cx, "/home/user/projects", "")); // 16: disabled path
        // 17 and 18: the commit boxes that would otherwise share a read-only state.
        inputs.push(input(
            window,
            cx,
            "Fix the crash when a rename and an edit meet",
            "",
        ));
        inputs.push(input(
            window,
            cx,
            "Fix the crash when a rename and an edit meet",
            "",
        ));
        let area = |window: &mut Window, cx: &mut Context<Self>, value: &str| {
            let value = value.to_string();
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(2, 6)
                    .default_value(value)
            })
        };
        let areas = vec![
            area(window, cx, ""),
            area(
                window,
                cx,
                "Short body of a commit.\n\nIt grows with its text.",
            ),
            area(window, cx, "node_modules/\ntarget/\n*.log"),
            area(window, cx, ""),
            area(window, cx, "Short body of a commit."),
            area(window, cx, "Short body of a commit."),
            area(
                window,
                cx,
                "Short body of a commit.\n\nIt grows with its text.",
            ),
            area(
                window,
                cx,
                "Short body of a commit.\n\nIt grows with its text.",
            ),
        ];
        let choice =
            |window: &mut Window, cx: &mut Context<Self>, items: &[&str], at: Option<usize>| {
                let items: Vec<SharedString> = items
                    .iter()
                    .map(|s| SharedString::from(s.to_string()))
                    .collect();
                cx.new(|cx| SelectState::new(items, at.map(IndexPath::new), window, cx))
            };
        let choices = vec![
            choice(window, cx, &["English", "Turkish", "German"], Some(0)),
            choice(
                window,
                cx,
                &["Every minute", "Every 5 minutes", "Never"],
                Some(1),
            ),
            choice(window, cx, &["Auto", "Always", "Never"], None),
            choice(window, cx, &["origin", "upstream"], Some(0)),
        ];
        Self {
            page,
            inputs,
            areas,
            choices,
            flags: [true, false, true, false, true, false, false, false],
            radio: 0,
            candidate: 0,
            action: 0,
        }
    }

    fn flag(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let this = cx.entity();
        move |value, _, cx| {
            this.update(cx, |lab, cx| {
                lab.flags[index] = value;
                cx.notify();
            });
        }
    }
}

fn cell(content: impl IntoElement) -> gpui_kit::Div {
    div().w(rems(22.)).max_w_full().child(content)
}

impl Render for Lab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.page {
            Page::TextInput => self.text_input(),
            Page::TextArea => self.text_area(),
            Page::Choice => self.choice(),
            Page::Toggles => self.toggles(cx),
            Page::Radio => self.radio(cx),
            Page::Path => self.path(),
            Page::Branch => self.branch(),
            Page::Layout => self.layout(),
            Page::CommitBox => self.commit_box(cx),
            Page::Assist => self.assist(cx),
            Page::Clone => self.clone_form(cx),
        }
    }
}

impl Lab {
    fn text_input(&self) -> gpui_kit::AnyElement {
        let i = &self.inputs;
        specimen(
            "Text input",
            "Medium (dialogs) and small (panes, preferences); filled by the caller's state. Focus shows on click.",
            variants()
                .columns(2)
                .variant("Empty (placeholder)", cell(TextInput::new("ti-empty", &i[0], "Branch name")))
                .variant("Filled", cell(TextInput::new("ti-filled", &i[1], "Branch")))
                .variant("Small", cell(TextInput::new("ti-small", &i[2], "Branch").small()))
                .variant("Mono", cell(TextInput::new("ti-mono", &i[6], "URL").mono(true)))
                .variant(
                    "Prefix icon",
                    cell(TextInput::new("ti-prefix", &i[13], "Name").prefix(Icon::new(Ph::GitBranch).small())),
                )
                .variant("Clearable", cell(TextInput::new("ti-clear", &i[3], "Remote").clearable(true)))
                .variant("Password reveal", cell(TextInput::new("ti-secret", &i[12], "Token").reveal(true)))
                .variant("Counter (soft 50, hard 72)", cell(TextInput::new("ti-count", &i[4], "Subject").counter(50, 72)))
                .variant("Counter past the hard limit", cell(TextInput::new("ti-count-hard", &i[11], "Subject").counter(50, 72)))
                .variant("Error", cell(TextInput::new("ti-error", &i[15], "Branch").error(true)))
                .variant("Disabled", cell(TextInput::new("ti-disabled", &i[14], "Branch").disabled(true)))
                .variant("Read-only", cell(TextInput::new("ti-readonly", &i[10], "Value").readonly(true)))
                .variant(
                    "Fixed width (narrow)",
                    TextInput::new("ti-narrow", &i[7], "Name").width(tenon_kit::foundations::tokens::width::FIELD_NARROW),
                )
                .variant(
                    "Counter alone",
                    h_flex().gap_3().child(LengthCounter::new(12, 50, 72)).child(LengthCounter::new(60, 50, 72)).child(LengthCounter::new(80, 50, 72)),
                ),
        )
        .into_any_element()
    }

    fn text_area(&self) -> gpui_kit::AnyElement {
        let a = &self.areas;
        specimen(
            "Text area",
            "Grows with its text between the rows its state sets; a counter under it when asked.",
            variants()
                .columns(2)
                .variant(
                    "Empty",
                    cell(TextArea::new("ta-empty", &a[0], "Description")),
                )
                .variant(
                    "Filled, auto-grow",
                    cell(TextArea::new("ta-filled", &a[1], "Description")),
                )
                .variant(
                    "Mono",
                    cell(TextArea::new("ta-mono", &a[2], "Patterns").mono(true)),
                )
                .variant(
                    "Small",
                    cell(TextArea::new("ta-small", &a[4], "Description").small()),
                )
                .variant(
                    "Counter",
                    cell(TextArea::new("ta-count", &a[1], "Description").counter(200, 500)),
                )
                .variant(
                    "Fixed height",
                    cell(TextArea::new("ta-fixed", &a[0], "Notes").height(rems(6.))),
                )
                .variant(
                    "Error",
                    cell(TextArea::new("ta-error", &a[3], "Message").error(true)),
                )
                .variant(
                    "Disabled",
                    cell(TextArea::new("ta-disabled", &a[5], "Description").disabled(true)),
                ),
        )
        .into_any_element()
    }

    fn choice(&self) -> gpui_kit::AnyElement {
        let c = &self.choices;
        specimen(
            "Choice",
            "A select at a standard width: narrow, standard, wide or the parent's.",
            variants()
                .columns(2)
                .variant("Standard", Choice::new("ch-std", &c[0], "Language"))
                .variant("Small", Choice::new("ch-small", &c[1], "Interval").small())
                .variant(
                    "Narrow",
                    Choice::new("ch-narrow", &c[3], "Remote").width(ChoiceWidth::Narrow),
                )
                .variant(
                    "Wide",
                    Choice::new("ch-wide", &c[1], "Interval").width(ChoiceWidth::Wide),
                )
                .variant(
                    "Full width, placeholder",
                    cell(
                        Choice::new("ch-full", &c[2], "Mode")
                            .width(ChoiceWidth::Full)
                            .placeholder("Pick a mode"),
                    ),
                )
                .variant(
                    "Disabled",
                    Choice::new("ch-disabled", &c[0], "Language").disabled(true),
                ),
        )
        .into_any_element()
    }

    fn toggles(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let f = self.flags;
        specimen(
            "Check and switch rows",
            "A label with a description. A check row's label toggles it; a switch row keeps the switch at the right.",
            variants()
                .columns(2)
                .variant("Check, on", cell(CheckRow::new("cr-on", "Clone submodules").checked(f[0]).on_change(self.flag(0, cx))))
                .variant("Check, off", cell(CheckRow::new("cr-off", "Amend").checked(f[1]).on_change(self.flag(1, cx))))
                .variant(
                    "With description",
                    cell(CheckRow::new("cr-desc", "Track the remote branch").description("Pull and push use it without arguments.").checked(f[2]).on_change(self.flag(2, cx))),
                )
                .variant("Indeterminate", cell(CheckRow::new("cr-ind", "Select all").indeterminate(true)))
                .variant("Disabled", cell(CheckRow::new("cr-dis", "Rebase").description("Needs a clean working tree.").disabled(true)))
                .variant("Switch, on", cell(SwitchRow::new("sr-on", "Fetch in the background").description("Every five minutes while the window is open.").checked(f[4]).on_change(self.flag(4, cx))))
                .variant("Switch, off", cell(SwitchRow::new("sr-off", "Auto-stash").checked(f[5]).on_change(self.flag(5, cx))))
                .variant("Switch, small", cell(SwitchRow::new("sr-small", "Show avatars").small().checked(f[6]).on_change(self.flag(6, cx))))
                .variant("Switch, disabled", cell(SwitchRow::new("sr-dis", "Sign commits").description("Set by the repository.").checked(true).disabled(true))),
        )
        .into_any_element()
    }

    fn radio(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let this = cx.entity();
        let pick = move |ix: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |lab, cx| {
                lab.radio = ix;
                cx.notify();
            });
        };
        let modes = || {
            [
                RadioOption::new("Fast-forward when possible")
                    .description("Moves the branch pointer, no merge commit."),
                RadioOption::new("Always create a merge commit")
                    .description("Keeps the branch's shape in History."),
                RadioOption::new("Squash")
                    .description("Combines the changes into one commit.")
                    .disabled(false),
                RadioOption::new("Fast-forward only").disabled(true),
            ]
        };
        specimen(
            "Radio group",
            "One of a few options, with optional descriptions; horizontal for short labels.",
            variants()
                .columns(2)
                .variant(
                    "Vertical with descriptions",
                    RadioGroup::new("rg-v", modes())
                        .selected(self.radio)
                        .on_change(pick.clone()),
                )
                .variant(
                    "Horizontal",
                    RadioGroup::new(
                        "rg-h",
                        [
                            RadioOption::new("Mixed"),
                            RadioOption::new("Soft"),
                            RadioOption::new("Hard"),
                        ],
                    )
                    .horizontal()
                    .selected(self.radio.min(2))
                    .on_change(pick),
                )
                .variant("Nothing selected", RadioGroup::new("rg-none", modes()))
                .variant(
                    "Disabled",
                    RadioGroup::new("rg-dis", modes())
                        .selected(1)
                        .disabled(true),
                ),
        )
        .into_any_element()
    }

    fn path(&self) -> gpui_kit::AnyElement {
        let i = &self.inputs;
        specimen(
            "Path field",
            "An input in the code font and a Browse button; the picker is the caller's.",
            variants()
                .columns(2)
                .variant(
                    "Browse button",
                    cell(
                        PathField::new("pf-1", &i[5], "Folder", "Browse…").on_browse(|_, _, _| {}),
                    ),
                )
                .variant(
                    "Icon only",
                    cell(
                        PathField::new("pf-2", &i[5], "Folder", "Browse")
                            .icon_only(true)
                            .on_browse(|_, _, _| {}),
                    ),
                )
                .variant(
                    "Small",
                    cell(PathField::new("pf-3", &i[5], "Git program", "Browse…").small()),
                )
                .variant(
                    "Error",
                    cell(PathField::new("pf-4", &i[8], "Folder", "Browse…").error(true)),
                )
                .variant(
                    "Disabled",
                    cell(PathField::new("pf-5", &i[16], "Folder", "Browse…").disabled(true)),
                ),
        )
        .into_any_element()
    }

    fn branch(&self) -> gpui_kit::AnyElement {
        specimen(
            "Branch field",
            "A branch, tag or commit as a pill in an input's frame; a button with a caret when it picks.",
            variants()
                .columns(2)
                .variant("Value", cell(BranchField::new("bf-1", "Start point").name(Some("main".into()))))
                .variant("Picker", cell(BranchField::new("bf-2", "Start point").name(Some("feature/login".into())).on_click(|_, _, _| {})))
                .variant("Tag", cell(BranchField::new("bf-3", "Start point").name(Some("v0.14.2".into())).icon(Ph::Tag).tone(Tone::Neutral).on_click(|_, _, _| {})))
                .variant("Empty", cell(BranchField::new("bf-4", "Branch").placeholder("Pick a branch").on_click(|_, _, _| {})))
                .variant("Small", cell(BranchField::new("bf-5", "Branch").name(Some("main".into())).small().on_click(|_, _, _| {})))
                .variant("Long name", cell(BranchField::new("bf-6", "Branch").name(Some("feature/a-very-long-branch-name-that-keeps-going-and-going".into())).on_click(|_, _, _| {})))
                .variant("Disabled", cell(BranchField::new("bf-7", "Branch").name(Some("main".into())).disabled(true).on_click(|_, _, _| {}))),
        )
        .into_any_element()
    }

    fn layout(&self) -> gpui_kit::AnyElement {
        let i = &self.inputs;
        v_flex()
            .w_full()
            .child(specimen(
                "Validation messages",
                "Under a control: a hint, a warning, an error, a valid value.",
                v_flex()
                    .gap_1()
                    .child(ValidationMessage::hint("A branch, tag or commit."))
                    .child(ValidationMessage::warning("This name is close to an existing branch."))
                    .child(ValidationMessage::error("A branch with this name already exists."))
                    .child(ValidationMessage::valid("The URL is reachable.")),
            ))
            .child(specimen(
                "Form row",
                "The label above (the dialogs' Field) or beside the control; required marks the label.",
                variants()
                    .columns(1)
                    .variant("Above, hint", FormRow::new("Name").hint("Letters, digits and dashes.").child(TextInput::new("fr-1", &i[1], "Name")))
                    .variant("Above, error", FormRow::new("Name").error("Already taken.").child(TextInput::new("fr-2", &i[2], "Name").error(true)))
                    .variant("Above, warning message", FormRow::new("Name").required(true).message(ValidationMessage::warning("Looks like a tag name.")).child(TextInput::new("fr-3", &i[1], "Name")))
                    .variant("Beside", FormRow::new("Remote").beside().hint("Where to push.").child(TextInput::new("fr-4", &i[3], "Remote")))
                    .variant("Beside, error", FormRow::new("Folder").beside().error("Does not exist.").child(TextInput::new("fr-5", &i[8], "Folder").error(true))),
            ))
            .child(specimen(
                "Form grid and section",
                "Rows stacked with the dialogs' gap; two columns put short fields side by side, a full cell takes a row.",
                v_flex()
                    .w(rems(34.))
                    .max_w_full()
                    .gap_4()
                    .child(
                        FormSection::new("Remote").description("Where the branch is pushed.").child(
                            FormGrid::new()
                                .columns(2)
                                .cell(FormRow::new("Remote").child(TextInput::new("fg-1", &i[3], "Remote")))
                                .cell(FormRow::new("Branch").child(TextInput::new("fg-2", &i[2], "Branch")))
                                .full(FormRow::new("URL").child(TextInput::new("fg-3", &i[6], "URL").mono(true)))
                                .cell(FormRow::new("User").child(TextInput::new("fg-4", &i[7], "User"))),
                        ),
                    )
                    .child(
                        FormSection::new("Options").divided(true).child(
                            FormGrid::new().cell(CheckRow::new("fg-5", "Prune on fetch").checked(true)).cell(CheckRow::new("fg-6", "Fetch tags")),
                        ),
                    ),
            ))
            .into_any_element()
    }

    fn commit_box(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let amend = {
            let flag = std::rc::Rc::new(self.flag(1, cx));
            move |v: bool, w: &mut Window, c: &mut App| flag(v, w, c)
        };
        let f = self.flags;
        let boxed = |content: CommitBox| {
            div()
                .w(rems(44.))
                .max_w_full()
                .border_1()
                .rounded(rems(0.25))
                .child(content)
        };
        specimen(
            "Commit box",
            "One card: subject with a counter (50 soft, 72 hard) and a slot at its end, description, assistant output, then Amend, a hint and Commit: blocked keeps the tooltip with the reason; split adds a menu arrow. Folded it is one row. 44rem wide here, as wide as its pane in the app.",
            variants()
                .columns(1)
                .variant(
                    "Ready",
                    boxed(
                        CommitBox::new("cb-ready", &self.inputs[9], &self.areas[1], "Subject", "Description", "Commit")
                            .amend("Amend", f[1], amend.clone())
                            .hint("3 files staged")
                            .commit_tooltip("Commit (Ctrl+Enter)"),
                    ),
                )
                .variant(
                    "Past the limit, with a split",
                    boxed(
                        CommitBox::new("cb-limit", &self.inputs[11], &self.areas[0], "Subject", "Description", "Commit")
                            .amend("Amend", true, amend.clone())
                            .split("More", Menu::new().item(MenuItem::new("Commit and push").icon(Ph::ArrowLineUp)))
                            .before_commit(ActionButton::outline("cb-limit-write", "Write").small().icon(Ph::Sparkle))
                            .subject_suffix(ActionButton::ghost("sparkle", "AI").xsmall().icon(Ph::Sparkle)),
                    ),
                )
                .variant(
                    "Blocked (nothing staged)",
                    boxed(
                        CommitBox::new("cb-blocked", &self.inputs[8], &self.areas[0], "Subject", "Description", "Commit")
                            .amend("Amend", false, amend.clone())
                            .blocked(Some("Stage something to commit".into())),
                    ),
                )
                .variant(
                    "In a narrow pane",
                    div().w(rems(22.)).child(boxed(
                        CommitBox::new("cb-narrow", &self.inputs[9], &self.areas[1], "Subject", "Description", "Commit 3 files")
                            .amend("Amend", false, amend.clone())
                            .before_commit(ActionButton::outline("cb-narrow-write", "Write").small().icon(Ph::Sparkle)),
                    )),
                )
                .variant(
                    "Folded",
                    boxed(
                        CommitBox::new("cb-short", &self.inputs[8], &self.areas[0], "Subject", "Description", "Commit")
                            .open(false)
                            .amend("Amend", false, amend.clone())
                            .before_commit(ActionButton::outline("cb-short-write", "Write").small().icon(Ph::Sparkle))
                            .split("More", Menu::new().item(MenuItem::new("Commit and push").icon(Ph::ArrowLineUp))),
                    ),
                )
                .variant(
                    "Committing",
                    boxed(
                        CommitBox::new("cb-committing", &self.inputs[17], &self.areas[6], "Subject", "Description", "Commit")
                            .loading(true),
                    ),
                )
                .variant(
                    "Writing (read-only inputs)",
                    boxed(
                        CommitBox::new("cb-writing", &self.inputs[18], &self.areas[7], "Subject", "Description", "Commit")
                            .writing(true)
                            .assist(AssistLine::new("cb-writing", AssistState::Writing, "Writing with Claude…")),
                    ),
                )
                .variant(
                    "AI before Commit, refine chips under it",
                    boxed(
                        CommitBox::new("cb-ai", &self.inputs[9], &self.areas[1], "Subject", "Description", "Commit")
                            .hint("3 files staged")
                            .before_commit(ActionButton::outline("cb-ai-write", "Write").small().icon(Ph::Sparkle))
                            .assist(
                                AssistChips::new("cb-ai-chips")
                                    .chip("shorter", Ph::ArrowsIn, "Shorter", |_, _, _| {})
                                    .chip("detail", Ph::ArrowsOut, "More detail", |_, _, _| {})
                                    .meta("Claude, 1.2k tokens", Some("What was sent".into()), |_, _, _| {}),
                            ),
                    ),
                ),
        )
        .into_any_element()
    }

    fn assist(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let candidates = [
            ("Add the login page", "Wires the form to the session store."),
            (
                "Add a login form",
                "Includes validation and a loading state.",
            ),
            ("Introduce login", ""),
        ];
        let total = candidates.len();
        let this = cx.entity();
        let page = move |step: i32| {
            let this = this.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, |lab, cx| {
                    lab.candidate = step_candidate(lab.candidate, 3, step);
                    cx.notify();
                });
            }
        };
        let (subject, body) = candidates[self.candidate];
        let this = cx.entity();
        let pick = move |ix: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |lab, cx| {
                lab.action = ix;
                cx.notify();
            });
        };
        let mut pager = CandidatePager::new("cp", "Three options", subject, self.candidate, total)
            .labels("Use", "Previous message", "Next message", "Close")
            .on_previous(page(-1))
            .on_next(page(1))
            .on_use(|_, _, _| {})
            .on_close(|_, _, _| {});
        if !body.is_empty() {
            pager = pager.body(body);
        }
        v_flex()
            .w_full()
            .child(specimen(
                "Assist line",
                "Streaming: spinner, status and Stop. After: the summary opens the details, with Undo.",
                variants()
                    .columns(1)
                    .variant("Writing", AssistLine::new("al-1", AssistState::Writing, "Writing with Claude…").on_stop(|_, _, _| {}))
                    .variant("Done", AssistLine::new("al-2", AssistState::Done, "Claude, 1.2k tokens, about $0.01").details_tooltip("What was sent").undo_tooltip("Bring back the previous message").on_details(|_, _, _| {}).on_undo(|_, _, _| {}))
                    .variant("Done, nothing to undo (no on_undo)", AssistLine::new("al-4", AssistState::Done, "Claude, 1.2k tokens, about $0.01").on_details(|_, _, _| {}))
                    .variant("Stopped", AssistLine::new("al-3", AssistState::Stopped, "Stopped").on_undo(|_, _, _| {}))
                    .variant("Writing, with a hint", AssistLine::new("al-5", AssistState::Writing, "Writing with Claude…").hint("Esc stops")),
            ))
            .child(specimen(
                "Assist chips",
                "Small outline actions under a written message; the last chip can carry a tooltip, the meta text at the end opens the details.",
                variants()
                    .columns(1)
                    .variant(
                        "Refine",
                        AssistChips::new("ac-1")
                            .chip("shorter", Ph::ArrowsIn, "Shorter", |_, _, _| {})
                            .chip("detail", Ph::ArrowsOut, "More detail", |_, _, _| {})
                            .chip("options", Ph::List, "Other options", |_, _, _| {})
                            .chip("undo", Ph::ArrowUUpLeft, "Undo", |_, _, _| {})
                            .tooltip("Bring back the previous message")
                            .meta("Claude, 1.2k tokens, about $0.01", Some("What was sent".into()), |_, _, _| {}),
                    )
                    .variant(
                        "One offer",
                        AssistChips::new("ac-2").chip("rephrase", Ph::PencilSimple, "Rewrite in this repository's style", |_, _, _| {}),
                    ),
            ))
            .child(specimen(
                "Candidate list",
                "Every option at once; a click picks one.",
                cell(
                    candidates
                        .iter()
                        .fold(CandidateList::new("cl", "Three options").close_label("Close"), |list, (subject, body)| {
                            list.item(*subject, (!body.is_empty()).then_some(*body))
                        })
                        .on_pick(|_, _, _| {})
                        .on_close(|_, _, _| {}),
                ),
            ))
            .child(specimen(
                "Candidate pager",
                "1/3 with previous and next; the arrows stop at the ends.",
                cell(pager),
            ))
            .child(specimen(
                "Action select",
                "A compact select for a row's action; the menu checks the current one.",
                variants()
                    .columns(2)
                    .variant("Pick", h_flex().gap_2().child(ActionSelect::new("as-1", "Action", ACTIONS, self.action).on_change(pick)).child(div().text_sm().child("a1b2c3d Add the login page")))
                    .variant("Drop", ActionSelect::new("as-2", "Action", ACTIONS, 5))
                    .variant("Disabled", ActionSelect::new("as-3", "Action", ACTIONS, 0).disabled(true)),
            ))
            .into_any_element()
    }

    fn clone_form(&self, _cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let i = &self.inputs;
        specimen(
            "Clone dialog form",
            "The Clone dialog's form: URL, folder with Browse, name, a check row.",
            div().w(rems(30.)).max_w_full().child(
                FormGrid::new()
                    .cell(
                        FormRow::new("Repository URL")
                            .child(TextInput::new("cl-url", &i[6], "Repository URL").mono(true)),
                    )
                    .cell(
                        FormRow::new("Folder").child(
                            PathField::new("cl-folder", &i[5], "Folder", "Browse")
                                .icon_only(true)
                                .on_browse(|_, _, _| {}),
                        ),
                    )
                    .cell(
                        FormRow::new("Name")
                            .hint("Follows the URL until you edit it.")
                            .child(TextInput::new("cl-name", &i[7], "Name")),
                    )
                    .cell(CheckRow::new("cl-recursive", "Clone submodules").checked(self.flags[0])),
            ),
        )
        .into_any_element()
    }
}
