use std::collections::VecDeque;
use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use br_agentic_contract::{AiTurnRef, IncomingItem, IncomingPort, ThreadAccess};
use br_agentic_harness::{
    CompactionPolicy, CompactionReport, ContextTokens, Harness, Instructions, RunEnd, RunLifecycle,
};
use br_agentic_harness_contract::Seed;
use br_llm_clients_core::{
    BoxFuture, CacheRequirement, CallOutcome, CallReport, Capabilities, CapabilitiesSpec, Client,
    ClientError, ClientRequest, ClientSettings, OutputMode, ReasoningLevel, StreamSink,
};
use br_llm_messages::{
    BlockId, CompactionBlock, ContentBlock, EntryId, HumanId, HumanMessage, IncomingEntry,
    InputTurn, ModelName, ModelResponse, OpaqueJson, PlainBlock, ReplayFormat, ReplayMaterial,
    ReplayPayload, ResponseEnding, ResponseMetadata, RuntimeToolCall, TextBlock, ToolName, TurnId,
    Usage,
};

use crate::common::*;

pub const BASE: &str = "Summarize the conversation. Quote the pending human request word for word.";
pub const SUMMARY: &str = "The human asked for a report; the agent wrote half of it.";

/// One answer that the scripted client gives.
pub enum Answer {
    Text {
        text: String,
        usage: u64,
    },
    ToolCall,
    /// A tool call whose report gives `usage` input tokens.
    ToolCallOf {
        usage: u64,
    },
    Refusal,
    CutText,
    Native {
        summary: String,
        replay: bool,
    },
    Empty,
    Fails,
    TooLong,
}

/// A model client double: it answers `capabilities`, serves the scripted answers in order, and
/// records every request it receives.
pub struct Scripted {
    compaction: bool,
    answers: Mutex<VecDeque<Answer>>,
    requests: Mutex<Vec<ClientRequest>>,
    settings: ClientSettings,
}

impl Scripted {
    pub fn new(compaction: bool, answers: Vec<Answer>) -> Result<Arc<Self>, Box<dyn Error>> {
        Ok(Arc::new(Self {
            compaction,
            answers: Mutex::new(answers.into()),
            requests: Mutex::new(Vec::new()),
            settings: ClientSettings::new(
                ModelName::new("scripted-model")?,
                ReasoningLevel::Off,
                CacheRequirement::NotRequired,
                CapabilitiesSpec::max_output_tokens_of(std::num::NonZeroU32::MIN),
            ),
        }))
    }

    pub fn requests(&self) -> Vec<ClientRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn next(&self) -> Option<Answer> {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }
}

fn block_id() -> Result<BlockId, br_llm_messages::Error> {
    BlockId::from_uuid(uuid())
}

fn outcome(answer: Answer, entry: EntryId) -> Result<CallOutcome, Box<dyn Error>> {
    let usage = Usage::of_input_tokens(40).with_output_tokens(10);
    let report = CallReport::new(Duration::from_millis(1))
        .with_usage(usage.clone())
        .with_model(ModelName::new("scripted-model")?)
        .with_provider("scripted");
    let (blocks, ending, usage) = match answer {
        Answer::Fails => {
            return Ok(CallOutcome::failure(report, ClientError::Transport));
        }
        Answer::TooLong => {
            return Ok(CallOutcome::failure(
                report,
                ClientError::ContextTooLong { limit: None },
            ));
        }
        Answer::Text { text, usage } => {
            let usage = Usage::of_input_tokens(usage).with_output_tokens(0);
            let report = CallReport::new(Duration::from_millis(1))
                .with_usage(usage.clone())
                .with_model(ModelName::new("scripted-model")?)
                .with_provider("scripted");
            let response = ModelResponse::new(
                entry,
                vec![ContentBlock::Text(TextBlock::new(block_id()?, text)?)],
                ResponseEnding::finished(),
                ResponseMetadata::new().with_usage(usage),
            )?;
            return Ok(CallOutcome::success(report, response)?);
        }
        Answer::ToolCallOf { usage } => (
            vec![ContentBlock::RuntimeToolCall(RuntimeToolCall::new(
                block_id()?,
                ToolName::new("lookup")?,
                OpaqueJson::parse("{}")?,
            )?)],
            ResponseEnding::tool_use(),
            Usage::of_input_tokens(usage).with_output_tokens(0),
        ),
        Answer::ToolCall => (
            vec![ContentBlock::RuntimeToolCall(RuntimeToolCall::new(
                block_id()?,
                ToolName::new("lookup")?,
                OpaqueJson::parse("{}")?,
            )?)],
            ResponseEnding::tool_use(),
            usage,
        ),
        Answer::Refusal => (Vec::new(), ResponseEnding::refusal(), usage),
        Answer::CutText => (
            vec![ContentBlock::Text(TextBlock::new(block_id()?, SUMMARY)?)],
            ResponseEnding::output_exhaustion(),
            usage,
        ),
        Answer::Empty => (Vec::new(), ResponseEnding::finished(), usage),
        Answer::Native { summary, replay } => {
            let mut block = CompactionBlock::new(block_id()?, summary)?;
            if replay {
                block = block.with_replay(ReplayMaterial::new(
                    ReplayFormat::new("scripted/compaction")?,
                    ReplayPayload::text("signature"),
                ));
            }
            (
                vec![ContentBlock::Compaction(block)],
                ResponseEnding::finished(),
                usage,
            )
        }
    };
    let response = ModelResponse::new(
        entry,
        blocks,
        ending,
        ResponseMetadata::new().with_usage(usage.clone()),
    )?;
    let report = CallReport::new(Duration::from_millis(1))
        .with_usage(usage)
        .with_model(ModelName::new("scripted-model")?)
        .with_provider("scripted");
    Ok(CallOutcome::success(report, response)?)
}

impl Client for Scripted {
    fn call<'a>(
        &'a self,
        request: &'a ClientRequest,
        _sink: &'a mut dyn StreamSink,
    ) -> BoxFuture<'a, CallOutcome> {
        Box::pin(async move {
            self.requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.clone());
            let answer = self.next().unwrap_or(Answer::Fails);
            outcome(answer, request.reply_entry()).unwrap_or_else(|_| {
                CallOutcome::failure(
                    CallReport::new(Duration::from_millis(1)),
                    ClientError::Transport,
                )
            })
        })
    }

    fn settings(&self) -> &ClientSettings {
        &self.settings
    }

    fn capabilities(&self) -> Capabilities {
        let mut spec = CapabilitiesSpec::nothing();
        spec.tools = true;
        spec.compaction = self.compaction;
        Capabilities::normalized(spec)
    }
}

pub fn policy(threshold: u64) -> Result<CompactionPolicy, Box<dyn Error>> {
    Ok(CompactionPolicy::new(Instructions::new(BASE)?)
        .with_threshold(ContextTokens::new(threshold)))
}

/// The gestures of a node, played by the test against the harness: the code under test is the
/// harness, never this rig.
pub struct Rig {
    pub world: World,
    pub harness: Harness<Doc>,
    pub scripted: Arc<Scripted>,
    pub client: Arc<dyn Client>,
    pub incoming: Arc<dyn IncomingPort>,
    pub history: Arc<dyn ThreadAccess>,
    pub turn: AiTurnRef,
}

impl Rig {
    pub async fn open(
        compaction: bool,
        answers: Vec<Answer>,
        policy: Option<CompactionPolicy>,
    ) -> Result<Self, Box<dyn Error>> {
        let world = World::new()?;
        let harness = world
            .builder()
            .mail(Arc::new(world.mail.clone()) as Arc<dyn br_agentic_harness::MailPort>)
            .build();
        harness
            .open(world.instance, world.turn_ref, Seed::empty(), policy)
            .await?;
        let scripted = Scripted::new(compaction, answers)?;
        let client = harness.client(scripted.clone() as Arc<dyn Client>);
        let incoming = harness.incoming().ok_or("no incoming adapter")?;
        let history = harness.history();
        let turn = world.turn()?;
        let rig = Self {
            world,
            harness,
            scripted,
            client,
            incoming,
            history,
            turn,
        };
        rig.human("Write the report.").await?;
        Ok(rig)
    }

    pub async fn human(&self, text: &str) -> Result<EntryId, Box<dyn Error>> {
        let id = entry_id()?;
        let message = HumanMessage::new(
            id,
            HumanId::from_uuid(uuid())?,
            vec![PlainBlock::Text(TextBlock::new(block_id()?, text)?)],
        )?;
        let turn = InputTurn::new(
            TurnId::from_uuid(uuid())?,
            vec![IncomingEntry::HumanMessage(message)],
        )?;
        self.history
            .add_input_turn(&self.world.thread, turn)
            .await?;
        Ok(id)
    }

    /// One model call of the agent, as a node makes it: open the response, call the wrapped
    /// client with the projected thread, complete the response.
    pub async fn step(&self) -> Result<ModelResponse, Box<dyn Error>> {
        let conversation = self.history.read(&self.world.thread).await?;
        let entry = entry_id()?;
        let request = ClientRequest::new(
            Some(br_llm_messages::PlainText::new("the prompt of the runner")?),
            conversation.project_for(self.world.agent),
            self.turn.id,
            entry,
            Vec::new(),
            OutputMode::Plain,
        )?;
        let mut stream = self
            .history
            .open_response(&self.world.thread, self.turn.clone(), entry)
            .await?;
        let outcome = self.client.call(&request, &mut *stream).await;
        drop(stream);
        let response = outcome.into_parts().1?;
        self.history
            .complete_response(&self.world.thread, self.turn.clone(), response.clone())
            .await?;
        Ok(response)
    }

    /// One read of the incoming items, as a node makes it at a boundary.
    pub async fn read(&self) -> Result<Vec<IncomingItem>, Box<dyn Error>> {
        Ok(self
            .incoming
            .items(&self.world.context(), None, limit(64)?)
            .await?
            .items)
    }

    /// Stores a compaction item in the open AI turn and marks it, as a node does.
    pub async fn store_and_mark(&self, item: &IncomingItem) -> Res {
        let IncomingItem::Entry(entry) = item else {
            return Err("not an entry item".into());
        };
        let entry = br_llm_messages::TurnEntry::try_from(entry.entry().clone())?;
        self.history
            .add_entry(&self.world.thread, self.turn.clone(), entry)
            .await?;
        self.incoming
            .mark_read(&self.world.context(), item.id())
            .await?;
        Ok(())
    }

    pub async fn close(&self) -> Result<Vec<CompactionReport>, Box<dyn Error>> {
        Ok(self
            .harness
            .close(self.world.instance, RunEnd::Completed)
            .await
            .into_result()?)
    }
}

pub fn compaction_of(item: &IncomingItem) -> Option<&br_llm_messages::Compaction> {
    match item {
        IncomingItem::Entry(entry) => match entry.entry() {
            IncomingEntry::Compaction(compaction) => Some(compaction),
            _ => None,
        },
        IncomingItem::Mail(_) => None,
    }
}

pub fn text(text: &str, usage: u64) -> Answer {
    Answer::Text {
        text: text.to_owned(),
        usage,
    }
}
