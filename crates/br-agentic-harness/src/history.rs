use std::sync::Arc;

use br_agentic_contract::{
    AiTurnRef, PortError, PortFuture, ResponseStream, ResultStreamBox, ThreadAccess, ThreadRef,
};
use br_agentic_harness_contract::HarnessHistory;
use br_llm_messages::{
    AgentId, Conversation, EntryId, InputTurn, ModelResponse, RuntimeToolResults, TurnClosure,
    TurnEntry,
};

use crate::compaction::Written;
use crate::mail_set::{conversation_mails, input_turn_mails, turn_entry_mail};
use crate::shared::Shared;

pub struct HistoryAdapter {
    inner: Arc<dyn HarnessHistory>,
    shared: Arc<Shared>,
}

impl HistoryAdapter {
    pub(crate) fn new(inner: Arc<dyn HarnessHistory>, shared: Arc<Shared>) -> Self {
        Self { inner, shared }
    }
}

impl HistoryAdapter {
    /// The entry to observe for the kept call of the agent, when a call is kept in the thread.
    fn watched(
        &self,
        thread: &ThreadRef,
        turn: &AiTurnRef,
        entry: impl FnOnce() -> TurnEntry,
    ) -> Option<(AgentId, Written)> {
        self.shared.kept.watches(*thread).then(|| {
            (
                turn.agent,
                Written::Entry {
                    turn: turn.id,
                    agent: turn.agent,
                    author: turn.author.clone(),
                    entry: Box::new(entry()),
                },
            )
        })
    }

    fn observe(&self, thread: &ThreadRef, watched: Option<(AgentId, Written)>) {
        if let Some((agent, written)) = watched {
            self.shared.kept.written(*thread, Some(agent), written);
        }
    }
}

impl ThreadAccess for HistoryAdapter {
    fn read<'a>(
        &'a self,
        thread: &'a ThreadRef,
    ) -> PortFuture<'a, Result<Conversation, PortError>> {
        Box::pin(async move {
            let conversation = self.inner.read(thread).await?;
            self.shared
                .mails
                .record(*thread, conversation_mails(&conversation));
            Ok(conversation)
        })
    }

    fn add_input_turn<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: InputTurn,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            let mails = input_turn_mails(&turn);
            let ids: Vec<EntryId> = turn.entries().iter().map(|entry| entry.id()).collect();
            let watched = self.shared.kept.watches(*thread).then(|| turn.clone());
            self.inner.add_input_turn(thread, turn).await?;
            self.shared.mails.record(*thread, mails);
            for id in ids {
                self.shared.compactions.written(*thread, id);
            }
            if let Some(turn) = watched {
                self.shared
                    .kept
                    .written(*thread, None, Written::Input(turn));
            }
            Ok(())
        })
    }

    fn add_entry<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        entry: TurnEntry,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            let mail = turn_entry_mail(&entry);
            let id = entry.id();
            let watched = self.watched(thread, &turn, || entry.clone());
            self.inner.add_entry(thread, turn, entry).await?;
            self.shared.mails.record(*thread, mail);
            self.shared.compactions.written(*thread, id);
            self.observe(thread, watched);
            Ok(())
        })
    }

    fn close_turn<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        closure: TurnClosure,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            let watched = self.watched(thread, &turn, || TurnEntry::TurnClosure(closure.clone()));
            self.inner.close_turn(thread, turn, closure).await?;
            self.observe(thread, watched);
            Ok(())
        })
    }

    fn open_response<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        entry: EntryId,
    ) -> PortFuture<'a, Result<ResponseStream, PortError>> {
        self.shared.kept.opened(entry, *thread, turn.agent);
        self.inner.open_response(thread, turn, entry)
    }

    fn complete_response<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        response: ModelResponse,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            let watched =
                self.watched(thread, &turn, || TurnEntry::ModelResponse(response.clone()));
            self.inner.complete_response(thread, turn, response).await?;
            self.observe(thread, watched);
            Ok(())
        })
    }

    fn discard_response<'a>(
        &'a self,
        thread: &'a ThreadRef,
        entry: EntryId,
    ) -> PortFuture<'a, Result<(), PortError>> {
        self.inner.discard_response(thread, entry)
    }

    fn open_result<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        entry: EntryId,
    ) -> PortFuture<'a, Result<ResultStreamBox, PortError>> {
        self.inner.open_result(thread, turn, entry)
    }

    fn complete_result<'a>(
        &'a self,
        thread: &'a ThreadRef,
        turn: AiTurnRef,
        result: RuntimeToolResults,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            let watched = self.watched(thread, &turn, || {
                TurnEntry::RuntimeToolResults(result.clone())
            });
            self.inner.complete_result(thread, turn, result).await?;
            self.observe(thread, watched);
            Ok(())
        })
    }

    fn discard_result<'a>(
        &'a self,
        thread: &'a ThreadRef,
        entry: EntryId,
    ) -> PortFuture<'a, Result<(), PortError>> {
        self.inner.discard_result(thread, entry)
    }
}
