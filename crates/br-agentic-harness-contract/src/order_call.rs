use std::sync::Arc;

use br_agentic_contract::{AgentLabel, Fields, PortFuture, RunContext};
use br_llm_clients_core::Client;
use br_llm_messages::TurnId;

use crate::compaction::{CompactOrder, CompactionReport};

/// The compaction order call: the runner calls it towards the harness, beside open and close.
/// It is not an operation of a harness port. It needs no open run and opens no box.
pub trait CompactionOrderCall<F: Fields>: Send + Sync {
    /// Makes one summary call as the agent of `context` would make its next call (the prompt
    /// and the tools of `label` and `snapshot`, on `client`), stores the compaction entry as the
    /// first entry of the AI turn `turn`, closes that turn as completed, and gives one report.
    fn compact<'a>(
        &'a self,
        order: CompactOrder,
        context: &'a RunContext,
        label: &'a AgentLabel,
        snapshot: &'a F,
        client: Arc<dyn Client>,
        turn: TurnId,
    ) -> PortFuture<'a, CompactionReport>;
}
