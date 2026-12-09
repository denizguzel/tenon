use tenon_model::{CommitDetails, CommitId, Error, LogPage, LogQuery, Result};

use crate::GitRepo;

impl GitRepo {
    /// A page of the log of all refs; see [`LogPage`] for the order.
    pub fn log(&self, query: &LogQuery) -> Result<LogPage> {
        let _ = query;
        Err(Error::internal("log: not implemented yet"))
    }

    pub fn commit_details(&self, id: &CommitId) -> Result<CommitDetails> {
        let _ = id;
        Err(Error::internal("commit_details: not implemented yet"))
    }
}
