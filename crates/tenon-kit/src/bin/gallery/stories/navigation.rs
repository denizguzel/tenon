//! Stories of `tenon_kit::navigation`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px, rems,
};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::text;
use tenon_kit::icons::Ph;
use tenon_kit::navigation::{
    Breadcrumb, IconTabs, NavStack, SearchResultHeader, SectionRail, SettingsNav, SubpageHeader,
    UnderlineTabs, slide,
};
use tenon_kit::setting::{SettingRow, SettingsGroup};

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "navigation.icon-tabs",
            section: "Navigation",
            title: "Icon tabs",
            build: |_, cx| stateless(icon_tabs, cx),
        },
        Story {
            id: "navigation.underline-tabs",
            section: "Navigation",
            title: "Underline tabs",
            build: |_, cx| stateless(underline_tabs, cx),
        },
        Story {
            id: "navigation.subpage-header",
            section: "Navigation",
            title: "Subpage header",
            build: |_, cx| stateless(subpage_header, cx),
        },
        Story {
            id: "navigation.search-result-header",
            section: "Navigation",
            title: "Search result header",
            build: |_, cx| stateless(search_result_header, cx),
        },
        Story {
            id: "navigation.breadcrumb",
            section: "Navigation",
            title: "Breadcrumb",
            build: |_, cx| stateless(breadcrumb, cx),
        },
        Story {
            id: "navigation.section-rail",
            section: "Navigation",
            title: "Section rail",
            build: |_, cx| stateless(section_rail, cx),
        },
        Story {
            id: "navigation.settings-nav",
            section: "Navigation",
            title: "Settings nav",
            build: |_, cx| stateless(settings_nav, cx),
        },
        Story {
            id: "navigation.drill-in",
            section: "Navigation",
            title: "Drill-in navigation",
            build: |_, cx| -> AnyView { cx.new(DrillIn::new).into() },
        },
    ]
}

fn sample_tabs(id: &'static str) -> IconTabs {
    IconTabs::new(id)
        .tab(Ph::SlidersHorizontal, "General")
        .tab(Ph::Eye, "Appearance")
        .tab(Ph::GitBranch, "Git")
        .tab(Ph::Key, "Integrations")
        .tab(Ph::Sparkle, "AI")
}

fn icon_tabs(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .gap_2()
        .child(specimen(
            "States",
            "Selected on a tint of the accent with the icon in the accent color; hover tints the \
             tab. Left and Right move the selection (try them in the drill-in story).",
            variants()
                .columns(1)
                .variant(
                    "First selected",
                    sample_tabs("tabs-first").selected(Some(0)),
                )
                .variant(
                    "Middle selected",
                    sample_tabs("tabs-middle").selected(Some(2)),
                )
                .variant(
                    "None selected (search results show)",
                    sample_tabs("tabs-none"),
                ),
        ))
        .child(specimen(
            "Trailing tab",
            "After a hairline: what belongs to the open repository, left out when none is open.",
            variants()
                .columns(1)
                .variant(
                    "Trailing selected",
                    sample_tabs("tabs-trailing")
                        .trailing(Ph::Folder, "Repository")
                        .selected(Some(5)),
                )
                .variant(
                    "Without it",
                    sample_tabs("tabs-no-trailing").selected(Some(4)),
                ),
        ))
        .into_any_element()
}

fn underline_tabs(_: &mut Window, _: &mut App) -> AnyElement {
    let tabs = |id: &'static str, selected: usize| {
        UnderlineTabs::new(id)
            .tab("History")
            .tab("Blame")
            .selected(selected)
    };
    specimen(
        "States",
        "The selected tab in the text color and medium with an accent line under it; the others muted, the text color on hover. Left and Right move the selection.",
        variants()
            .columns(1)
            .variant("First selected", tabs("underline-first", 0))
            .variant("Second selected", tabs("underline-second", 1)),
    )
    .into_any_element()
}

fn subpage_header(_: &mut Window, _: &mut App) -> AnyElement {
    specimen(
        "Header of a drill-in page",
        "The back button carries the parent's name; the hint is optional.",
        variants()
            .columns(2)
            .variant(
                "Title and hint",
                SubpageHeader::new("sub-hint", "AI", "Privacy rules")
                    .hint("Which repositories and files the model may never see."),
            )
            .variant(
                "Title only",
                SubpageHeader::new("sub-title", "General", "Folders"),
            )
            .variant(
                "Long title",
                SubpageHeader::new(
                    "sub-long",
                    "Integrations",
                    "Credentials and the helpers that remember them for every hosting service",
                )
                .hint("A hint that is long enough to wrap onto a second line in a narrow pane."),
            ),
    )
    .into_any_element()
}

fn search_result_header(_: &mut Window, _: &mut App) -> AnyElement {
    let query = "privacy";
    let group = |id: &'static str, header: SearchResultHeader| {
        div().w_full().child(
            SettingsGroup::new()
                .title_element(header)
                .row(
                    SettingRow::new(format!("{id}-a"), "Privacy rules")
                        .description("Which repositories and files the model may never see.")
                        .highlight_matches(query),
                )
                .row(
                    SettingRow::new(format!("{id}-b"), "Mask secrets before sending")
                        .value("Always")
                        .highlight_matches(query),
                ),
        )
    };
    specimen(
        "Title of a group of results",
        "The section's icon, where the hits live and a Show link (a Link). It is a settings group's title, over the rows that matched.",
        variants()
            .columns(1)
            .variant(
                "Three levels",
                group(
                    "hit-1",
                    SearchResultHeader::new("hit-1", Ph::Sparkle, ["AI", "Privacy rules", "Always"])
                        .on_show(|_: &ClickEvent, _, _| {}),
                ),
            )
            .variant(
                "One level",
                group(
                    "hit-2",
                    SearchResultHeader::new("hit-2", Ph::GitBranch, ["Git"])
                        .on_show(|_: &ClickEvent, _, _| {}),
                ),
            )
            .variant(
                "Own link text",
                group(
                    "hit-3",
                    SearchResultHeader::new("hit-3", Ph::Eye, ["Appearance", "Theme"])
                        .show_label("Open")
                        .on_show(|_: &ClickEvent, _, _| {}),
                ),
            ),
    )
    .into_any_element()
}

fn breadcrumb(_: &mut Window, _: &mut App) -> AnyElement {
    specimen(
        "Breadcrumb",
        "Names with a chevron between; the last one is the strongest. It sets no text size of its own: it takes its parent's. Truncates when narrow.",
        variants()
            .columns(1)
            .variant(
                "Three, in text_sm",
                div()
                    .text_sm()
                    .child(Breadcrumb::new(["AI", "Privacy rules", "Always"])),
            )
            .variant(
                "Three, in text_xs",
                div()
                    .text_xs()
                    .child(Breadcrumb::new(["AI", "Privacy rules", "Always"])),
            )
            .variant(
                "One, in text_sm",
                div().text_sm().child(Breadcrumb::new(["General"])),
            )
            .variant(
                "Narrow, in text_sm",
                div().text_sm().w(rems(12.)).child(Breadcrumb::new([
                    "Integrations",
                    "Hosting services",
                    "Credentials",
                ])),
            ),
    )
    .into_any_element()
}

fn section_rail(_: &mut Window, _: &mut App) -> AnyElement {
    let rail = |id: &'static str, selected: Option<usize>| {
        div().w(rems(11.)).child(
            SectionRail::new(id)
                .item(Ph::SlidersHorizontal, "General")
                .item(Ph::Eye, "Appearance")
                .item(Ph::GitBranch, "Git")
                .item(Ph::Key, "Integrations")
                .item(Ph::Sparkle, "AI")
                .selected(selected),
        )
    };
    specimen(
        "Section rail",
        "One row per section; the selected one on a tint of the accent, the others tint on hover.",
        variants()
            .variant("Second selected", rail("rail-1", Some(1)))
            .variant("Last selected", rail("rail-2", Some(4)))
            .variant("None selected", rail("rail-3", None)),
    )
    .into_any_element()
}

/// Tabs, pages and subpages with the slide, the way a settings dialog uses them.
struct DrillIn {
    nav: NavStack<&'static str>,
}

impl DrillIn {
    fn new(_: &mut Context<Self>) -> Self {
        Self {
            nav: NavStack::new(0),
        }
    }

    const TABS: [(&'static str, &'static str); 3] =
        [("general", "General"), ("git", "Git"), ("ai", "AI")];

    /// The title of a subpage.
    fn title(page: &str) -> &'static str {
        match page {
            "folders" => "Folders",
            "privacy" => "Privacy rules",
            "always" => "Always",
            "never" => "Never",
            _ => "Page",
        }
    }

    /// The pages `page` (or the tab's own page when `None`) links to.
    fn links(tab: usize, page: Option<&str>) -> &'static [&'static str] {
        match (tab, page) {
            (0, None) => &["folders"],
            (2, None) => &["privacy"],
            (2, Some("privacy")) => &["always", "never"],
            _ => &[],
        }
    }
}

impl Render for DrillIn {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, radius) = (theme.border, theme.radius_lg);
        let view = cx.entity();
        let tabs = IconTabs::new("drill-tabs")
            .tab(Ph::SlidersHorizontal, "General")
            .tab(Ph::GitBranch, "Git")
            .tab(Ph::Sparkle, "AI")
            .trailing(Ph::Folder, "Repository")
            .selected(Some(self.nav.tab()))
            .on_change(move |ix, _, cx| {
                view.update(cx, |this, cx| {
                    if this.nav.select_tab(ix) {
                        cx.notify();
                    }
                });
            });

        let tab = self.nav.tab();
        let page = self.nav.current().copied();
        let tab_title: SharedString = Self::TABS.get(tab).map_or("Repository", |t| t.1).into();
        let mut content = v_flex().w_full().gap_1();
        if let Some(page) = page {
            let parent: SharedString = self
                .nav
                .parent()
                .map_or(tab_title.clone(), |parent| Self::title(parent).into());
            let view = cx.entity();
            content = content.child(
                SubpageHeader::new("drill-back", parent, Self::title(page))
                    .hint("A placeholder page; its rows open deeper ones.")
                    .on_back(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.nav.pop();
                            cx.notify();
                        });
                    }),
            );
        } else {
            content = content.child(div().px_1().pb_3().child(text::title(tab_title.clone())));
        }
        let links = Self::links(tab, page);
        if links.is_empty() {
            content = content.child(EmptyState::line("drill-empty", "Nothing more here."));
        } else {
            let mut group = SettingsGroup::new();
            for &link in links {
                let view = cx.entity();
                group = group.row(
                    SettingRow::new(format!("link-{link}"), Self::title(link)).on_click(
                        move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                this.nav.push(link);
                                cx.notify();
                            });
                        },
                    ),
                );
            }
            content = content.child(group);
        }

        v_flex()
            .w(px(560.))
            .gap_3()
            .p_4()
            .rounded(radius)
            .border_1()
            .border_color(border)
            .child(h_flex().justify_center().child(tabs))
            .child(div().h_px().w_full().bg(border))
            .child(div().min_h(rems(14.)).child(slide(
                "drill-page",
                self.nav.direction(),
                self.nav.generation(),
                content,
            )))
    }
}

fn settings_nav(_: &mut Window, cx: &mut App) -> AnyElement {
    let border = cx.theme().border;
    let nav = |id: &'static str, compact: bool, selected: Option<usize>, counts: bool| {
        let nav = SettingsNav::new(id)
            .item(Ph::SlidersHorizontal, "General")
            .item(Ph::Eye, "Appearance")
            .item(Ph::GitBranch, "Git")
            .item(Ph::Key, "Integrations")
            .item(Ph::Sparkle, "AI")
            .divider("This repository")
            .trailing(Ph::BookBookmark, "work")
            .selected(selected)
            .compact(compact);
        let nav = if counts {
            nav.counts([0, 3, 0, 1, 2, 0])
        } else {
            nav
        };
        div()
            .h(px(300.))
            .border_1()
            .border_color(border)
            .rounded(px(6.))
            .overflow_hidden()
            .child(nav)
    };
    v_flex()
        .gap_2()
        .child(specimen(
            "Rows, divider and the icon rail",
            "30 px rows with a small icon; the selected one on `list_active` with its icon in \
             the accent; hover tints. After a hairline and a muted label come the rows of the \
             current context. Compact turns it into a 46 px icon rail whose rows show their \
             label as a tooltip (hover one). The search field goes in the nav with `.search(..)`.",
            h_flex()
                .gap_6()
                .items_start()
                .child(nav("nav-full", false, Some(1), false))
                .child(nav("nav-rail", true, Some(1), false)),
        ))
        .child(specimen(
            "Search hits",
            "`counts` puts the number of hits after each label and dims the rows without one; \
             nothing is selected while the results show.",
            nav("nav-hits", false, None, true),
        ))
        .into_any_element()
}
