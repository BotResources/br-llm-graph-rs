use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use br_agentic_contract::{InstanceId, ThreadRef};
use br_llm_clients_core::{Client, ClientRequest};
use br_llm_messages::{AgentId, Author, EntryId, InputTurn, TurnEntry, TurnId, Usage};

/// An entry that the node wrote through the history adapter after the kept call.
#[derive(Clone)]
pub(crate) enum Written {
    Entry {
        turn: TurnId,
        agent: AgentId,
        author: Author,
        entry: Box<TurnEntry>,
    },
    Input(InputTurn),
}

/// The last call of one agent of a run: the request, the client below the client adapter that
/// received it, the usage of its answer, and what was written since.
#[derive(Clone)]
pub(crate) struct Kept {
    pub(crate) instance: InstanceId,
    pub(crate) request: Arc<ClientRequest>,
    pub(crate) client: Arc<dyn Client>,
    pub(crate) usage: Option<Usage>,
    pub(crate) since: Vec<Written>,
}

#[derive(Default)]
struct State {
    responses: HashMap<EntryId, (ThreadRef, AgentId)>,
    kept: HashMap<(ThreadRef, AgentId), Kept>,
}

/// What the client adapter keeps, per agent of a run. It observes the calls; it never changes one.
#[derive(Default)]
pub(crate) struct KeptCalls {
    state: Mutex<State>,
}

impl KeptCalls {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The node opened the response `entry` of `agent` in `thread`: the call that follows
    /// carries that entry as its reply entry.
    pub(crate) fn opened(&self, entry: EntryId, thread: ThreadRef, agent: AgentId) {
        self.state().responses.insert(entry, (thread, agent));
    }

    /// The thread and the agent of the call whose reply entry is `entry`, once.
    pub(crate) fn relate(&self, entry: EntryId) -> Option<(ThreadRef, AgentId)> {
        self.state().responses.remove(&entry)
    }

    pub(crate) fn keep(&self, thread: ThreadRef, agent: AgentId, kept: Kept) {
        self.state().kept.insert((thread, agent), kept);
    }

    /// Adds a written entry to the kept call of its agent, or of every agent of the thread when
    /// the entry belongs to no agent.
    pub(crate) fn written(&self, thread: ThreadRef, agent: Option<AgentId>, written: Written) {
        let mut state = self.state();
        for ((kept_thread, kept_agent), kept) in state.kept.iter_mut() {
            if *kept_thread == thread && agent.is_none_or(|agent| agent == *kept_agent) {
                kept.since.push(written.clone());
            }
        }
    }

    /// Whether a call is kept in `thread`: only then are the entries written there observed.
    pub(crate) fn watches(&self, thread: ThreadRef) -> bool {
        self.state().kept.keys().any(|(kept, _)| *kept == thread)
    }

    pub(crate) fn get(&self, thread: ThreadRef, agent: AgentId) -> Option<Kept> {
        self.state().kept.get(&(thread, agent)).cloned()
    }

    pub(crate) fn forget(&self, thread: ThreadRef, agent: AgentId) {
        self.state().kept.remove(&(thread, agent));
    }

    /// Drops what was kept for the run of `instance`.
    pub(crate) fn drop_run(&self, instance: InstanceId) {
        self.state()
            .kept
            .retain(|_, kept| kept.instance != instance);
    }
}
