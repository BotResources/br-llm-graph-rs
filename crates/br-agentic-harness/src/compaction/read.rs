use br_agentic_contract::{IncomingContext, IncomingItem, PortError};
use br_agentic_harness_contract::CompactionReport;
use br_llm_messages::Compaction;

use crate::compaction::history::next_history;
use crate::compaction::instruction::instruction_text;
use crate::compaction::measure::measure;
use crate::compaction::runs::Pending;
use crate::compaction::summary::{SummaryInput, Unmade, summarize};
use crate::shared::Shared;

/// At a read of a run whose policy holds a threshold: measures the context of the agent and,
/// above the threshold, makes the one summary call. Gives the compaction entry to hand over.
/// A compaction that is not made, or that fails, is reported and never fails the read.
pub(crate) async fn compact_at_read(
    shared: &Shared,
    context: &IncomingContext,
    read: &[IncomingItem],
) -> Option<Compaction> {
    let compactions = &shared.compactions;
    let threshold = compactions.threshold(context.instance)?;
    let kept = shared
        .kept
        .get(context.thread, context.agent)
        .filter(|kept| kept.instance == context.instance)?;
    let before = measure(&kept, read)?;
    if before <= threshold {
        return None;
    }
    let policy = compactions.policy(context.instance)?;
    let history = match next_history(&kept) {
        Ok(history) => history,
        Err(error) => {
            compactions.stop(
                context.instance,
                CompactionReport::Failed {
                    error: PortError::fault(error),
                },
            );
            return None;
        }
    };
    let input = SummaryInput {
        system: kept.request.system().cloned(),
        history,
        reply_turn: kept.request.reply_turn(),
        tools: kept.request.tools().to_vec(),
        instruction: instruction_text(policy.instructions()),
    };
    match summarize(&kept.client, input, context.agent).await {
        Ok(summarized) => {
            let entry = summarized.entry.clone();
            let pending = Pending::new(
                context.agent,
                summarized.entry,
                before,
                summarized.kind,
                summarized.usage,
            );
            compactions
                .hand_over(context.instance, pending)
                .then_some(entry)
        }
        Err(Unmade::NotMade(reason)) => {
            compactions.stop(context.instance, CompactionReport::NotMade { reason });
            None
        }
        Err(Unmade::Failed(error)) => {
            compactions.stop(context.instance, CompactionReport::Failed { error });
            None
        }
    }
}
