use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Mutex, MutexGuard, PoisonError};

use br_agentic_contract::{InstanceId, PortError};
use br_agentic_harness_contract::{CompactionPolicy, CompactionReport};

/// The compaction state of one run: its policy and the reports made so far.
pub(crate) struct RunCompaction {
    #[expect(
        dead_code,
        reason = "read by the measure, which needs the upstream minors"
    )]
    pub(crate) policy: Option<CompactionPolicy>,
    pub(crate) reports: Vec<CompactionReport>,
}

/// The compaction state of every open run, by instance. What is kept for one run is never read
/// for another, and it is dropped at close.
#[derive(Default)]
pub(crate) struct Compactions {
    runs: Mutex<HashMap<InstanceId, RunCompaction>>,
}

impl Compactions {
    fn runs(&self) -> MutexGuard<'_, HashMap<InstanceId, RunCompaction>> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Refuses a policy that this minor does not serve.
    pub(crate) fn check(policy: Option<&CompactionPolicy>) -> Result<(), PortError> {
        match policy {
            Some(policy) if !policy.keep().is_zero() => Err(PortError::refused(
                "this harness serves a compaction keep of zero messages only",
            )),
            _ => Ok(()),
        }
    }

    /// Whether the instance holds a run.
    pub(crate) fn holds(&self, instance: InstanceId) -> bool {
        self.runs().contains_key(&instance)
    }

    /// Starts the run of the instance with its policy. Refused when the instance holds a run.
    pub(crate) fn start(
        &self,
        instance: InstanceId,
        policy: Option<CompactionPolicy>,
    ) -> Result<(), PortError> {
        match self.runs().entry(instance) {
            Entry::Occupied(_) => Err(PortError::refused("the instance is open already")),
            Entry::Vacant(slot) => {
                slot.insert(RunCompaction {
                    policy,
                    reports: Vec::new(),
                });
                Ok(())
            }
        }
    }

    /// Ends the run of the instance and gives its reports, in the order in which they were made.
    pub(crate) fn finish(&self, instance: InstanceId) -> Vec<CompactionReport> {
        self.runs()
            .remove(&instance)
            .map(|run| run.reports)
            .unwrap_or_default()
    }
}
