use std::collections::BTreeSet;
use std::error::Error;
use std::sync::Arc;

use br_agentic_contract::{AiTurnRef, IncomingItem, IncomingPort, ThreadAccess};
use br_agentic_harness::{
    CompactionPolicy, CompactionReport, ContextTokens, Harness, Instructions, RunEnd, RunLifecycle,
};
use br_agentic_harness_contract::Seed;
use br_llm_clients_core::{
    BoxFuture, CacheRequirement, CallOutcome, Capabilities, CapabilitiesSpec, Client, ClientError,
    ClientRequest, ClientSettings, OutputMode, ReasoningLevel, StreamSink,
};
use br_llm_clients_mock::{MockClient, Reply, Sketch};
use br_llm_messages::{
    BlockId, CompactionBlock, ContentBlock, EntryId, HumanId, HumanMessage, IncomingEntry,
    InputTurn, ModelName, ModelResponse, PlainBlock, ReplayFormat, ReplayMaterial, ReplayPayload,
    ResponseEnding, ResponseMetadata, TextBlock, TurnId, Usage,
};

use crate::common::*;

pub const BASE: &str = "Summarize the conversation. Quote the pending human request word for word.";
pub const SUMMARY: &str = "The human asked for a report; the agent wrote half of it.";
const MODEL: &str = "scripted-model";

/// One answer that the scripted client gives.
pub enum Answer {
    Text {
        text: String,
        usage: u64,
    },
    /// A text whose report gives this usage, cache counts included.
    TextWith {
        text: String,
        usage: Usage,
    },
    ToolCall,
    /// A tool call whose report gives `usage` input tokens.
    ToolCallOf {
        usage: u64,
    },
    Refusal,
    /// A refusal that still holds text: from core 0.7 the client gives it as `ContentBlocked`.
    RefusalWithText,
    /// A refusal that holds a tool call: from core 0.7 the client gives it as `ContentBlocked`.
    RefusalWithToolCall,
    /// A refusal that holds a tool call, given as a response by a client that does not judge
    /// the answer before it gives it.
    ServedRefusalWithToolCall,
    CutText,
    Native {
        summary: String,
        replay: bool,
    },
    Empty,
    Fails,
    TooLong,
}

/// The model client of the compaction tests: a `MockClient` of br-llm-clients-mock, built with
/// the capabilities of the test and scripted with one reply per answer, in order. The mock
/// names no provider in its report; `Scripted` names one, as a provider library does, unless
/// it is built `unnamed`.
pub struct Scripted {
    mock: MockClient,
    provider: Option<&'static str>,
    /// The calls, by their index, whose response is given with the ending `refusal`.
    served_refusals: BTreeSet<usize>,
}

impl Scripted {
    pub fn new(compaction: bool, answers: Vec<Answer>) -> Result<Arc<Self>, Box<dyn Error>> {
        Self::build(compaction, answers, Some("scripted"))
    }

    /// A client whose call report names no provider.
    pub fn unnamed(compaction: bool, answers: Vec<Answer>) -> Result<Arc<Self>, Box<dyn Error>> {
        Self::build(compaction, answers, None)
    }

    fn build(
        compaction: bool,
        answers: Vec<Answer>,
        provider: Option<&'static str>,
    ) -> Result<Arc<Self>, Box<dyn Error>> {
        let settings = ClientSettings::new(
            ModelName::new(MODEL)?,
            ReasoningLevel::Off,
            CacheRequirement::NotRequired,
            CapabilitiesSpec::max_output_tokens_of(std::num::NonZeroU32::MIN),
        );
        let capabilities = Capabilities::new(CapabilitiesSpec {
            compaction,
            ..CapabilitiesSpec::everything()
        })?;
        let mock = MockClient::new(settings, capabilities);
        let mut served_refusals = BTreeSet::new();
        for (index, answer) in answers.into_iter().enumerate() {
            if matches!(answer, Answer::ServedRefusalWithToolCall) {
                served_refusals.insert(index);
            }
            mock.push_reply(reply(answer)?);
        }
        Ok(Arc::new(Self {
            mock,
            provider,
            served_refusals,
        }))
    }

    pub fn requests(&self) -> Vec<ClientRequest> {
        self.mock
            .log()
            .iter()
            .map(|call| call.request().clone())
            .collect()
    }
}

impl Client for Scripted {
    fn call<'a>(
        &'a self,
        request: &'a ClientRequest,
        sink: &'a mut dyn StreamSink,
    ) -> BoxFuture<'a, CallOutcome> {
        Box::pin(async move {
            let index = self.mock.log().len();
            let mut outcome = self.mock.call(request, sink).await;
            if self.served_refusals.contains(&index) {
                outcome = served_refusal(outcome);
            }
            let Some(provider) = self.provider else {
                return outcome;
            };
            let (report, result) = outcome.into_parts();
            let report = report.with_provider(provider);
            match result {
                Ok(response) => CallOutcome::success(report.clone(), response)
                    .unwrap_or_else(|_| CallOutcome::failure(report, ClientError::Transport)),
                Err(error) => CallOutcome::failure(report, error),
            }
        })
    }

    fn settings(&self) -> &ClientSettings {
        self.mock.settings()
    }

    fn capabilities(&self) -> Capabilities {
        self.mock.capabilities()
    }
}

/// The same response, with the ending `refusal`: what a client that does not judge the answer
/// gives for a refusal that holds a tool call.
fn served_refusal(outcome: CallOutcome) -> CallOutcome {
    let (report, result) = outcome.into_parts();
    let refused = result.and_then(|response| {
        ModelResponse::new(
            response.id(),
            response.blocks().to_vec(),
            ResponseEnding::refusal(),
            response.metadata(),
        )
        .map_err(|_| ClientError::Transport)
    });
    match refused {
        Ok(response) => CallOutcome::success(report.clone(), response)
            .unwrap_or_else(|_| CallOutcome::failure(report, ClientError::Transport)),
        Err(error) => CallOutcome::failure(report, error),
    }
}

fn block_id() -> Result<BlockId, br_llm_messages::Error> {
    BlockId::from_uuid(uuid())
}

fn sketch(usage: Usage) -> Sketch {
    Sketch::new().usage(usage).model(MODEL)
}

fn reply(answer: Answer) -> Result<Reply, Box<dyn Error>> {
    let usage = Usage::of_input_tokens(40).with_output_tokens(10);
    let model = ModelName::new(MODEL)?;
    let built = match answer {
        Answer::Fails => Reply::failure(ClientError::Transport)
            .model(model)
            .build()?,
        Answer::TooLong => Reply::failure(ClientError::ContextTooLong {
            limit: None,
            detail: None,
        })
        .model(model)
        .build()?,
        Answer::Text { text, usage } => {
            Reply::success(sketch(Usage::of_input_tokens(usage).with_output_tokens(0)).text(text))
                .build()?
        }
        Answer::TextWith { text, usage } => Reply::success(sketch(usage).text(text)).build()?,
        Answer::ToolCall | Answer::ServedRefusalWithToolCall => {
            Reply::success(sketch(usage).tool_call("lookup", "{}")).build()?
        }
        Answer::ToolCallOf { usage } => Reply::success(
            sketch(Usage::of_input_tokens(usage).with_output_tokens(0)).tool_call("lookup", "{}"),
        )
        .build()?,
        Answer::Refusal => {
            Reply::success(sketch(usage).ending(ResponseEnding::refusal())).build()?
        }
        Answer::RefusalWithText => Reply::success(
            sketch(usage)
                .text("I will not summarize this.")
                .ending(ResponseEnding::refusal()),
        )
        .build()?,
        Answer::RefusalWithToolCall => Reply::success(
            sketch(usage)
                .tool_call("lookup", "{}")
                .ending(ResponseEnding::refusal()),
        )
        .build()?,
        Answer::CutText => Reply::success(
            sketch(usage)
                .text(SUMMARY)
                .ending(ResponseEnding::output_exhaustion()),
        )
        .build()?,
        Answer::Empty => Reply::success(sketch(usage)).build()?,
        Answer::Native { summary, replay } => {
            let mut block = CompactionBlock::new(block_id()?, summary)?;
            if replay {
                block = block.with_replay(ReplayMaterial::new(
                    ReplayFormat::new("scripted/compaction")?,
                    ReplayPayload::text("signature"),
                ));
            }
            let response = ModelResponse::new(
                EntryId::from_uuid(uuid())?,
                vec![ContentBlock::Compaction(block)],
                ResponseEnding::finished(),
                ResponseMetadata::new().with_usage(usage).with_model(model),
            )?;
            Reply::success(response).build()?
        }
    };
    Ok(built)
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
        Self::open_with(Scripted::new(compaction, answers)?, policy).await
    }

    pub async fn open_with(
        scripted: Arc<Scripted>,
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

    /// One model call of the agent whose answer is never written: the node opens the response,
    /// calls the wrapped client, then drops the answer.
    pub async fn step_unwritten(&self) -> Res {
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
        outcome.into_parts().1?;
        Ok(())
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
