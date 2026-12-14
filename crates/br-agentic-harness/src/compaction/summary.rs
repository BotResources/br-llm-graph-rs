use std::sync::Arc;

use br_agentic_contract::PortError;
use br_agentic_harness_contract::{NotMadeReason, SummaryKind};
use br_llm_clients_core::{
    BoxFuture, Client, ClientError, ClientRequest, OutputMode, StreamSink, ToolSpec,
};
use br_llm_messages::{
    AgentId, Compaction, CompactionProducer, ContentBlock, EntryId, IncomingEntry, ModelResponse,
    PlainText, ProjectedThread, ReplayMaterial, ResponseDelta, ResponseEnding, TurnEntry, TurnId,
    Usage, Uuid,
};

/// The sink of a summary call: no part of its answer is written as an answer of the agent.
struct OwnSink;

impl StreamSink for OwnSink {
    fn send<'a>(&'a mut self, _delta: ResponseDelta) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// What a summary call is made of: the same system prompt, tools and thread as the request that
/// the agent would send next, and the instruction.
pub(crate) struct SummaryInput {
    pub(crate) system: Option<PlainText>,
    pub(crate) history: ProjectedThread,
    pub(crate) reply_turn: TurnId,
    pub(crate) tools: Vec<ToolSpec>,
    pub(crate) instruction: String,
}

/// A summary call that gave a compaction entry.
pub(crate) struct Summarized {
    pub(crate) entry: Compaction,
    pub(crate) kind: SummaryKind,
    pub(crate) usage: Option<Usage>,
}

/// A summary call that gave no compaction entry.
pub(crate) enum Unmade {
    NotMade(NotMadeReason),
    Failed(PortError),
}

fn new_entry_id() -> Result<EntryId, Unmade> {
    EntryId::from_uuid(Uuid::now_v7()).map_err(|error| Unmade::Failed(PortError::fault(error)))
}

/// The last entry of the projected thread that is not a turn closure: what the summary covers
/// up to. A closure is never sent to a model, and a thread store may make its own closure entry
/// with an id of its own, so a summary never names one.
fn last_entry(history: &ProjectedThread) -> Option<EntryId> {
    history.turns().iter().rev().find_map(|turn| {
        if let Some(ai) = turn.as_ai() {
            ai.entries()
                .iter()
                .rev()
                .find(|entry| !matches!(entry, TurnEntry::TurnClosure(_)))
                .map(TurnEntry::id)
        } else {
            turn.as_input()
                .and_then(|input| input.entries().last().map(|entry| entry.id()))
        }
    })
}

fn request(input: &SummaryInput, native: bool) -> Result<ClientRequest, Unmade> {
    let fault = |error: br_llm_clients_core::BuildError| Unmade::Failed(PortError::fault(error));
    let request = ClientRequest::new(
        input.system.clone(),
        input.history.clone(),
        input.reply_turn,
        new_entry_id()?,
        input.tools.clone(),
        OutputMode::Plain,
    )
    .map_err(fault)?;
    let instruction = PlainText::new(input.instruction.clone())
        .map_err(|error| Unmade::Failed(PortError::fault(error)))?;
    if native {
        request.with_compaction(instruction).map_err(fault)
    } else {
        Ok(request
            .with_last_user_text(instruction)
            .map_err(fault)?
            .with_tool_calls_forbidden())
    }
}

fn is_tool_call(block: &ContentBlock) -> bool {
    matches!(
        block,
        ContentBlock::RuntimeToolCall(_) | ContentBlock::ProviderToolCall(_)
    )
}

/// The summary of the answer, and its replay material for a native summary.
///
/// A refusal is judged before the blocks: an answer that refuses is `Refused` whatever it holds,
/// a tool call included. A client of the family gives such an answer as `ContentBlocked` (see
/// [`unmade_of`]); this rule holds for a client that gives it as a response.
fn summary_of(
    response: &ModelResponse,
    kind: SummaryKind,
) -> Result<(String, Option<ReplayMaterial>), NotMadeReason> {
    if matches!(
        response.ending(),
        ResponseEnding::Refusal { .. } | ResponseEnding::Filtering { .. }
    ) {
        return Err(NotMadeReason::Refused);
    }
    if response.blocks().iter().any(is_tool_call) {
        return Err(NotMadeReason::ToolCall);
    }
    if matches!(response.ending(), ResponseEnding::OutputExhaustion { .. }) {
        return Err(NotMadeReason::OutputExhausted);
    }
    match kind {
        SummaryKind::Native => response
            .blocks()
            .iter()
            .find_map(|block| match block {
                ContentBlock::Compaction(block) => {
                    Some((block.summary().to_owned(), block.replay().cloned()))
                }
                _ => None,
            })
            .ok_or(NotMadeReason::NoSummary),
        SummaryKind::Text => {
            let text: String = response
                .blocks()
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text(block) => Some(block.text().as_str()),
                    _ => None,
                })
                .collect();
            if text.trim().is_empty() {
                Err(NotMadeReason::NoSummary)
            } else {
                Ok((text, None))
            }
        }
    }
}

/// Whether the thread holds something for `agent` to summarize: an entry after the latest
/// compaction entry of the agent, or anywhere when it has none, that is not a turn closure. The
/// closure of the turn that holds a compaction, and a turn that holds only a closure (a failed
/// order, for one), are not new.
fn holds_new(history: &ProjectedThread, agent: AgentId) -> bool {
    let mut new = false;
    for turn in history.turns() {
        if let Some(ai) = turn.as_ai() {
            for entry in ai.entries() {
                match entry {
                    TurnEntry::Compaction(compaction) if compaction.agent() == agent => new = false,
                    TurnEntry::TurnClosure(_) => {}
                    _ => new = true,
                }
            }
        } else if let Some(input) = turn.as_input() {
            for entry in input.entries() {
                match entry {
                    IncomingEntry::Compaction(compaction) if compaction.agent() == agent => {
                        new = false;
                    }
                    _ => new = true,
                }
            }
        }
    }
    new
}

/// Makes the one summary call on `client`, native when the client declares the compaction
/// capability, else text, with its own sink.
pub(crate) async fn summarize(
    client: &Arc<dyn Client>,
    input: SummaryInput,
    agent: AgentId,
) -> Result<Summarized, Unmade> {
    let covers_up_to = last_entry(&input.history)
        .filter(|_| holds_new(&input.history, agent))
        .ok_or(Unmade::NotMade(NotMadeReason::NothingToSummarize))?;
    let kind = if client.capabilities().compaction() {
        SummaryKind::Native
    } else {
        SummaryKind::Text
    };
    let request = request(&input, kind == SummaryKind::Native)?;
    let mut sink = OwnSink;
    let (report, result) = client.call(&request, &mut sink).await.into_parts();
    let response = result.map_err(unmade_of)?;
    let (summary, replay) = summary_of(&response, kind).map_err(Unmade::NotMade)?;
    let mut entry = Compaction::new(new_entry_id()?, agent, summary, covers_up_to)
        .map_err(|error| Unmade::Failed(PortError::fault(error)))?;
    if let Some(replay) = replay {
        entry = entry.with_replay(replay);
    }
    if kind == SummaryKind::Native
        && let (Some(platform), Some(model)) = (report.provider(), report.model())
        && let Ok(producer) = CompactionProducer::new(platform, model.as_str())
    {
        entry = entry.with_producer(producer);
    }
    Ok(Summarized {
        entry,
        kind,
        usage: report.usage().cloned(),
    })
}

/// A client of the family judges an answer before it gives it: from `br-llm-clients-core` 0.7 a
/// refusal is always `ContentBlocked`, whatever it holds (text, a tool call or a structured
/// value), and an answer with no content is `ReplyUnusable`. Both are answers of the model, not
/// faults, so they give the reasons the answer would give. The detail of the provider is not
/// carried: the report `Refused` holds no detail.
fn unmade_of(error: ClientError) -> Unmade {
    match error {
        ClientError::ContentBlocked { .. } => Unmade::NotMade(NotMadeReason::Refused),
        ClientError::ReplyUnusable { ending, .. } => Unmade::NotMade(match ending {
            ResponseEnding::OutputExhaustion { .. } => NotMadeReason::OutputExhausted,
            ResponseEnding::Refusal { .. } | ResponseEnding::Filtering { .. } => {
                NotMadeReason::Refused
            }
            _ => NotMadeReason::NoSummary,
        }),
        error => Unmade::Failed(PortError::fault(error)),
    }
}
