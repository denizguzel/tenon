use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, ElementId, IntoElement as _, ParentElement as _,
    Styled as _, div, ease_out_quint, rems,
};

/// Which way the last move went, for the page's slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Nothing moved yet, or a tab was picked: no animation.
    #[default]
    None,
    /// A page was pushed: the new page comes in from the right.
    Forward,
    /// A page was popped: the previous page comes in from the left.
    Back,
}

/// Where a view is: the current tab and the pages opened on top of it, last on top.
///
/// `P` identifies a page. Picking another tab clears the pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavStack<P> {
    tab: usize,
    pages: Vec<P>,
    direction: Direction,
    moves: u64,
}

impl<P> NavStack<P> {
    /// A stack on `tab` with no page opened.
    pub fn new(tab: usize) -> Self {
        Self {
            tab,
            pages: Vec::new(),
            direction: Direction::None,
            moves: 0,
        }
    }

    /// The current tab.
    pub fn tab(&self) -> usize {
        self.tab
    }

    /// The page on top, or `None` while the tab's own page shows.
    pub fn current(&self) -> Option<&P> {
        self.pages.last()
    }

    /// The page below the one on top, `None` when the top is the first page or none is open.
    pub fn parent(&self) -> Option<&P> {
        self.pages.len().checked_sub(2).map(|ix| &self.pages[ix])
    }

    /// The pages opened, bottom first.
    pub fn pages(&self) -> &[P] {
        &self.pages
    }

    /// How many pages are open; 0 on the tab's own page.
    pub fn depth(&self) -> usize {
        self.pages.len()
    }

    /// Whether Back has somewhere to go.
    pub fn can_go_back(&self) -> bool {
        !self.pages.is_empty()
    }

    /// Direction of the last move.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Counts every move; a new value tells [`slide`] to play again.
    pub fn generation(&self) -> u64 {
        self.moves
    }

    /// Switches to `tab` and closes every page. Returns false (changing nothing) if it is the
    /// current tab with no page open.
    pub fn select_tab(&mut self, tab: usize) -> bool {
        if tab == self.tab && self.pages.is_empty() {
            return false;
        }
        self.tab = tab;
        self.pages.clear();
        self.moved(Direction::None);
        true
    }

    /// Opens `page` on top.
    pub fn push(&mut self, page: P) {
        self.pages.push(page);
        self.moved(Direction::Forward);
    }

    /// Closes the page on top and returns it, `None` when none is open.
    pub fn pop(&mut self) -> Option<P> {
        let page = self.pages.pop()?;
        self.moved(Direction::Back);
        Some(page)
    }

    /// Closes every page, going back once; the tab stays.
    pub fn reset(&mut self) {
        if !self.pages.is_empty() {
            self.pages.clear();
            self.moved(Direction::Back);
        }
    }

    /// Goes to `tab` with `pages` open, as a search result's Show does; no animation.
    pub fn jump(&mut self, tab: usize, pages: Vec<P>) {
        self.tab = tab;
        self.pages = pages;
        self.moved(Direction::None);
    }

    fn moved(&mut self, direction: Direction) {
        self.direction = direction;
        self.moves += 1;
    }
}

/// Wraps `content` so it slides and fades in the way `direction` says (from the right going
/// forward, from the left going back, nothing for [`Direction::None`]). Pass the stack's
/// [`NavStack::generation`] so every move plays it again; reduced motion shows the page at
/// once.
pub fn slide(
    id: impl Into<ElementId>,
    direction: Direction,
    generation: u64,
    content: impl gpui_kit::IntoElement,
) -> AnyElement {
    let page = div().w_full().child(content);
    let sign = match direction {
        Direction::None => return page.into_any_element(),
        Direction::Forward => 1.,
        Direction::Back => -1.,
    };
    let id: ElementId = id.into();
    page.relative()
        .with_animation(
            (id, generation.to_string()),
            Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
            move |this, delta| this.opacity(delta).left(rems(0.67 * sign * (1. - delta))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_pop_track_direction() {
        let mut nav = NavStack::new(0);
        assert_eq!(nav.direction(), Direction::None);
        nav.push("ai");
        nav.push("privacy");
        assert_eq!(nav.direction(), Direction::Forward);
        assert_eq!(nav.current(), Some(&"privacy"));
        assert_eq!(nav.parent(), Some(&"ai"));
        assert_eq!(nav.depth(), 2);
        assert_eq!(nav.pop(), Some("privacy"));
        assert_eq!(nav.direction(), Direction::Back);
        assert_eq!(nav.parent(), None);
        assert!(nav.can_go_back());
    }

    #[test]
    fn pop_on_empty_changes_nothing() {
        let mut nav = NavStack::<&str>::new(1);
        let generation = nav.generation();
        assert_eq!(nav.pop(), None);
        assert_eq!(nav.generation(), generation);
        assert_eq!(nav.direction(), Direction::None);
        assert!(!nav.can_go_back());
    }

    #[test]
    fn selecting_a_tab_clears_pages() {
        let mut nav = NavStack::new(0);
        nav.push("a");
        assert!(nav.select_tab(2));
        assert_eq!((nav.tab(), nav.depth()), (2, 0));
        assert_eq!(nav.direction(), Direction::None);
        assert!(!nav.select_tab(2));
        // The same tab with a page open goes back to the tab's own page.
        nav.push("b");
        assert!(nav.select_tab(2));
        assert_eq!(nav.depth(), 0);
    }

    #[test]
    fn reset_goes_back_once_and_keeps_the_tab() {
        let mut nav = NavStack::new(3);
        nav.push(1);
        nav.push(2);
        nav.reset();
        assert_eq!((nav.tab(), nav.depth()), (3, 0));
        assert_eq!(nav.direction(), Direction::Back);
        let generation = nav.generation();
        nav.reset();
        assert_eq!(nav.generation(), generation);
    }

    #[test]
    fn jump_sets_everything_without_animation() {
        let mut nav = NavStack::new(0);
        nav.push("x");
        nav.jump(4, vec!["a", "b"]);
        assert_eq!(nav.tab(), 4);
        assert_eq!(nav.pages(), &["a", "b"]);
        assert_eq!(nav.direction(), Direction::None);
    }

    #[test]
    fn every_move_changes_the_generation() {
        let mut nav = NavStack::new(0);
        let a = nav.generation();
        nav.push(1);
        let b = nav.generation();
        nav.pop();
        assert!(a < b && b < nav.generation());
    }
}
