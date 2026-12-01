use br_agentic_contract::PortError;

use crate::compaction::report::CompactionReport;

/// What close gives: the compaction reports of the run, in the order in which they were made,
/// and the first failure of an act of close, if any. The reports are given whatever the end.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Closed {
    pub reports: Vec<CompactionReport>,
    pub failure: Option<PortError>,
}

impl Closed {
    pub fn new(reports: Vec<CompactionReport>, failure: Option<PortError>) -> Self {
        Self { reports, failure }
    }

    /// The first failure of close as an error, the reports as the success.
    pub fn into_result(self) -> Result<Vec<CompactionReport>, PortError> {
        match self.failure {
            Some(failure) => Err(failure),
            None => Ok(self.reports),
        }
    }
}
