use std::sync::Arc;

use br_agentic_contract::{
    AgentLabel, AiTurnRef, Fields, PortError, PortFuture, PromptPort, RunContext, ThreadAccess,
    ToolsPort,
};
use br_agentic_harness_contract::{
    CompactOrder, CompactionOrderCall, CompactionReport, StoredCompaction,
};
use br_llm_clients_core::Client;
use br_llm_messages::{ClosureReason, EntryId, PlainText, TurnClosure, TurnEntry, TurnId, Uuid};

use crate::compaction::instruction::instruction_text;
use crate::compaction::summary::{SummaryInput, Unmade, summarize};
use crate::harness::Harness;

impl<F: Fields> Harness<F> {
    async fn input_of_order(
        &self,
        order: &CompactOrder,
        context: &RunContext,
        label: &AgentLabel,
        snapshot: &F,
        turn: TurnId,
    ) -> Result<SummaryInput, PortError> {
        let conversation = self.history.read(&context.thread).await?;
        let prompt = self.prompt.prompt(snapshot, label).await?;
        let system = PlainText::new(prompt).map_err(PortError::fault)?;
        let tools = self.tools.tools(snapshot, context).await?;
        if !self.shared.compactions.holds(context.instance) {
            self.shared.mails.release(context.instance);
        }
        Ok(SummaryInput {
            system: Some(system),
            history: conversation.project_for(context.agent),
            reply_turn: turn,
            tools: tools.iter().map(|tool| tool.spec().clone()).collect(),
            instruction: instruction_text(order.instructions()),
        })
    }

    async fn order(
        &self,
        order: CompactOrder,
        context: &RunContext,
        label: &AgentLabel,
        snapshot: &F,
        client: Arc<dyn Client>,
        turn: TurnId,
    ) -> Result<CompactionReport, PortError> {
        let input = self
            .input_of_order(&order, context, label, snapshot, turn)
            .await?;
        let summarized = match summarize(&client, input, context.agent).await {
            Ok(summarized) => summarized,
            Err(Unmade::NotMade(reason)) => return Ok(CompactionReport::NotMade { reason }),
            Err(Unmade::Failed(error)) => return Err(error),
        };
        let target = AiTurnRef {
            id: turn,
            agent: context.agent,
            author: context.author.clone(),
        };
        let entry = summarized.entry.id();
        let covers_up_to = summarized.entry.covers_up_to();
        self.history
            .add_entry(
                &context.thread,
                target.clone(),
                TurnEntry::Compaction(summarized.entry),
            )
            .await?;
        let closure = TurnClosure::new(
            EntryId::from_uuid(Uuid::now_v7()).map_err(PortError::fault)?,
            ClosureReason::completed(),
        );
        self.history
            .close_turn(&context.thread, target, closure)
            .await?;
        Ok(CompactionReport::Stored(StoredCompaction::new(
            entry,
            covers_up_to,
            None,
            summarized.kind,
            summarized.usage,
        )))
    }
}

impl<F: Fields> CompactionOrderCall<F> for Harness<F> {
    fn compact<'a>(
        &'a self,
        order: CompactOrder,
        context: &'a RunContext,
        label: &'a AgentLabel,
        snapshot: &'a F,
        client: Arc<dyn Client>,
        turn: TurnId,
    ) -> PortFuture<'a, CompactionReport> {
        Box::pin(async move {
            self.order(order, context, label, snapshot, client, turn)
                .await
                .unwrap_or_else(|error| CompactionReport::Failed { error })
        })
    }
}
