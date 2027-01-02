//! Loading something whose source keeps changing: one load at a time, where asking for the
//! same again waits for the one that runs. GPUI-free.

use tenon_model::OpId;

/// The load that runs for a view that shows one thing at a time.
#[derive(Debug)]
pub(crate) struct LatestLoad<R> {
    running: Option<Running<R>>,
}

#[derive(Debug)]
struct Running<R> {
    request: R,
    op: OpId,
    /// Asked for again since it started: what it brings may be out of date.
    again: bool,
}

/// What to do about a request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Load it, after stopping `replaced`, which nobody waits for anymore.
    Start { replaced: Option<OpId> },
    /// It is being loaded; [`LatestLoad::arrived`] tells to load it once more.
    Joined,
}

impl<R> Default for LatestLoad<R> {
    fn default() -> Self {
        Self { running: None }
    }
}

impl<R: PartialEq> LatestLoad<R> {
    /// Asks for `request`, to be loaded as `op`.
    pub(crate) fn ask(&mut self, request: R, op: OpId) -> Asked {
        if let Some(running) = &mut self.running
            && running.request == request
        {
            running.again = true;
            return Asked::Joined;
        }
        let replaced = self.abandon();
        self.running = Some(Running {
            request,
            op,
            again: false,
        });
        Asked::Start { replaced }
    }

    /// Nothing is wanted anymore. Returns the load to stop.
    pub(crate) fn abandon(&mut self) -> Option<OpId> {
        self.running.take().map(|running| running.op)
    }

    /// The load `op` ended. `None` if it was replaced, so its result is not wanted;
    /// otherwise show it, and load again if this says so.
    pub(crate) fn arrived(&mut self, op: OpId) -> Option<bool> {
        self.running
            .take_if(|running| running.op == op)
            .map(|running| running.again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_load_arrives_however_often_it_is_asked_for_again() {
        let mut load = LatestLoad::default();
        assert_eq!(load.ask("a", OpId(1)), Asked::Start { replaced: None });
        for op in 2..50 {
            assert_eq!(load.ask("a", OpId(op)), Asked::Joined);
        }
        // Shown, and loaded once more for everything asked meanwhile.
        assert_eq!(load.arrived(OpId(1)), Some(true));
        assert_eq!(load.ask("a", OpId(50)), Asked::Start { replaced: None });
        assert_eq!(load.arrived(OpId(50)), Some(false));
        assert_eq!(load.abandon(), None);
    }

    #[test]
    fn another_request_replaces_the_running_one() {
        let mut load = LatestLoad::default();
        load.ask("a", OpId(1));
        assert_eq!(load.ask("a", OpId(2)), Asked::Joined);
        let replaced = Some(OpId(1));
        assert_eq!(load.ask("b", OpId(3)), Asked::Start { replaced });
        assert_eq!(load.arrived(OpId(1)), None);
        assert_eq!(load.arrived(OpId(3)), Some(false));
    }

    #[test]
    fn an_abandoned_load_is_not_shown() {
        let mut load = LatestLoad::default();
        load.ask("a", OpId(1));
        assert_eq!(load.abandon(), Some(OpId(1)));
        assert_eq!(load.arrived(OpId(1)), None);
    }
}
