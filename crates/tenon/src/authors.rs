//! History's author strip: the most active authors as chips over the commit list, on one
//! line, as many as fit. GPUI-free, so the fitting is tested.

/// The most authors the strip lays out; the line rarely has room for more.
pub(crate) const STRIP_MAX: usize = 24;

/// How many of the chips fit in `available`, given where each one ends, measured from the
/// start of the line (so the gaps between them count).
pub(crate) fn fitting(ends: &[f32], available: f32) -> usize {
    ends.iter().take_while(|end| **end <= available).count()
}

/// How many chips to show when `shown` show now: fewer as soon as they no longer fit, more
/// only when they fit with `slack` to spare. The "+N more" chip beside them changes width
/// with N, which changes the room left; the slack keeps the two from taking turns.
pub(crate) fn settle(shown: usize, ends: &[f32], available: f32, slack: f32) -> usize {
    let fit = fitting(ends, available);
    if fit > shown {
        fitting(ends, available - slack).max(shown)
    } else {
        fit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_fit_until_the_line_is_full() {
        // Chips 50, 40 and 60 wide, 4 apart.
        let ends = [50., 94., 158.];
        assert_eq!(fitting(&ends, 0.), 0);
        assert_eq!(fitting(&ends, 50.), 1);
        assert_eq!(fitting(&ends, 93.), 1);
        assert_eq!(fitting(&ends, 94.), 2);
        assert_eq!(fitting(&ends, 158.), 3);
        assert_eq!(fitting(&ends, 1_000.), 3);
        assert_eq!(fitting(&[], 100.), 0);
    }

    #[test]
    fn settling_shrinks_at_once_and_grows_with_room_to_spare() {
        let ends = [50., 94., 158.];
        // Too narrow for the two shown: down to one.
        assert_eq!(settle(2, &ends, 80., 10.), 1);
        // Room for two, but not with the slack: stays at one.
        assert_eq!(settle(1, &ends, 98., 10.), 1);
        // Room for two with the slack.
        assert_eq!(settle(1, &ends, 104., 10.), 2);
        // Room for all three, but with the slack only for two.
        assert_eq!(settle(1, &ends, 160., 10.), 2);
        assert_eq!(settle(3, &ends, 158., 10.), 3);
        // Nothing measured yet.
        assert_eq!(settle(0, &ends, 1_000., 10.), 3);
    }
}
