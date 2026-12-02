use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Mutex, MutexGuard, PoisonError};

use br_agentic_contract::{InstanceId, PortError, ThreadRef};
use br_agentic_harness_contract::{
    CompactionPolicy, CompactionReport, ContextTokens, StoredCompaction, SummaryKind,
};
use br_llm_messages::{AgentId, Compaction, EntryId, Usage};

/// A compaction entry handed to the node and not marked yet.
#[derive(Clone)]
pub(crate) struct Pending {
    pub(crate) agent: AgentId,
    pub(crate) entry: Compaction,
    pub(crate) before: ContextTokens,
    pub(crate) kind: SummaryKind,
    pub(crate) usage: Option<Usage>,
    written: bool,
}

impl Pending {
    pub(crate) fn new(
        agent: AgentId,
        entry: Compaction,
        before: ContextTokens,
        kind: SummaryKind,
        usage: Option<Usage>,
    ) -> Self {
        Self {
            agent,
            entry,
            before,
            kind,
            usage,
            written: false,
        }
    }
}

/// The compaction state of one run.
struct RunCompaction {
    thread: ThreadRef,
    policy: Option<CompactionPolicy>,
    reports: Vec<CompactionReport>,
    stopped: bool,
    pending: Option<Pending>,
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

    pub(crate) fn holds(&self, instance: InstanceId) -> bool {
        self.runs().contains_key(&instance)
    }

    /// Starts the run of the instance in `thread` with its policy. Refused when the instance
    /// holds a run.
    pub(crate) fn start(
        &self,
        instance: InstanceId,
        thread: ThreadRef,
        policy: Option<CompactionPolicy>,
    ) -> Result<(), PortError> {
        match self.runs().entry(instance) {
            Entry::Occupied(_) => Err(PortError::refused("the instance is open already")),
            Entry::Vacant(slot) => {
                slot.insert(RunCompaction {
                    thread,
                    policy,
                    reports: Vec::new(),
                    stopped: false,
                    pending: None,
                });
                Ok(())
            }
        }
    }

    /// Ends the run of the instance and gives its reports, in the order in which they were made.
    /// A compaction entry that the node has not written gives a report Failed.
    pub(crate) fn finish(&self, instance: InstanceId) -> Vec<CompactionReport> {
        let Some(mut run) = self.runs().remove(&instance) else {
            return Vec::new();
        };
        if let Some(pending) = run.pending
            && !pending.written
        {
            run.reports.push(CompactionReport::Failed {
                error: PortError::fault("the node did not write the compaction entry"),
            });
        }
        run.reports
    }

    /// The one open run held in `thread`; none when no run, or several runs, hold it.
    pub(crate) fn instance_of(&self, thread: ThreadRef) -> Option<InstanceId> {
        let runs = self.runs();
        let mut holders = runs
            .iter()
            .filter(|(_, run)| run.thread == thread)
            .map(|(instance, _)| *instance);
        match (holders.next(), holders.next()) {
            (Some(instance), None) => Some(instance),
            _ => None,
        }
    }

    /// The threshold of the run, when it may still compact by itself.
    pub(crate) fn threshold(&self, instance: InstanceId) -> Option<ContextTokens> {
        self.runs()
            .get(&instance)
            .filter(|run| !run.stopped && run.pending.is_none())
            .and_then(|run| run.policy.as_ref())
            .and_then(CompactionPolicy::threshold)
    }

    pub(crate) fn policy(&self, instance: InstanceId) -> Option<CompactionPolicy> {
        self.runs()
            .get(&instance)
            .and_then(|run| run.policy.clone())
    }

    /// The compaction entry handed to `agent` and not marked yet.
    pub(crate) fn pending(&self, instance: InstanceId, agent: AgentId) -> Option<Compaction> {
        self.runs()
            .get(&instance)
            .and_then(|run| run.pending.as_ref())
            .filter(|pending| pending.agent == agent)
            .map(|pending| pending.entry.clone())
    }

    /// Records a compaction entry to hand over, unless the run was closed meanwhile.
    pub(crate) fn hand_over(&self, instance: InstanceId, pending: Pending) -> bool {
        match self.runs().get_mut(&instance) {
            Some(run) if run.pending.is_none() => {
                run.pending = Some(pending);
                true
            }
            _ => false,
        }
    }

    /// A compaction that was not made or that failed: the run makes no other summary call.
    pub(crate) fn stop(&self, instance: InstanceId, report: CompactionReport) {
        if let Some(run) = self.runs().get_mut(&instance) {
            run.stopped = true;
            run.reports.push(report);
        }
    }

    /// The node wrote `entry` in `thread`: when it is the pending compaction entry of the run,
    /// the report is Stored.
    pub(crate) fn written(&self, thread: ThreadRef, entry: EntryId) {
        let mut runs = self.runs();
        for run in runs.values_mut().filter(|run| run.thread == thread) {
            let Some(pending) = run.pending.as_mut() else {
                continue;
            };
            if pending.written || pending.entry.id() != entry {
                continue;
            }
            pending.written = true;
            let stored = StoredCompaction::new(
                entry,
                pending.entry.covers_up_to(),
                Some(pending.before),
                pending.kind,
                pending.usage.clone(),
            );
            run.reports.push(CompactionReport::Stored(stored));
        }
    }

    /// The node marked `entry`. True when it was the pending compaction entry of the run; the
    /// run then measures again from a later model call.
    pub(crate) fn marked(&self, instance: InstanceId, entry: EntryId) -> bool {
        let mut runs = self.runs();
        let Some(run) = runs.get_mut(&instance) else {
            return false;
        };
        if run
            .pending
            .as_ref()
            .is_some_and(|pending| pending.entry.id() == entry)
        {
            if run.pending.take().is_some_and(|pending| !pending.written) {
                run.reports.push(CompactionReport::Failed {
                    error: PortError::fault("the node marked a compaction entry it did not write"),
                });
            }
            return true;
        }
        false
    }
}
