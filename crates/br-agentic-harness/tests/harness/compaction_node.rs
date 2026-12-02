//! A real ReAct node of br-agentic-nodes, wired on the harness adapters (client, incoming,
//! history, prompt, tools) the way a Runner wires it. The code under test is the harness and
//! its meeting with the node; no gesture of the node is played by the test.

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use br_agentic_contract::memory::{FixedThreadPort, MemoryAgentPort};
use br_agentic_contract::{
    AgentLabel, PortError, PortFuture, ReactOutcome, ReactOutcomePort, WebAccess,
};
use br_agentic_harness::{CompactionReport, Harness, RunEnd, RunLifecycle, SummaryKind};
use br_agentic_harness_contract::Seed;
use br_agentic_nodes::{
    AuthorSource, FallbackList, ModelClient, Ports, ReactAgent, ReactSpec, Settings, StepLimit,
    ThinkingExpectation, Timeouts,
};
use br_graph_contract::{CancelToken, Event, Input, Node, State};
use br_llm_clients_core::{Client, ClientRequest, RenderedPart, render_history};
use br_llm_messages::{Conversation, IncomingEntry, Turn, TurnEntry};

use crate::common::*;
use crate::compaction_rig::{Answer, SUMMARY, Scripted, compaction_of, policy, text};

const ASK: &str = "marker-write-the-report";

struct Outcome;

impl ReactOutcomePort<Doc> for Outcome {
    fn update<'a>(
        &'a self,
        _snapshot: &'a Doc,
        _outcome: &'a ReactOutcome,
    ) -> PortFuture<'a, Result<i64, PortError>> {
        Box::pin(async { Ok(1) })
    }
}

struct NodeRig {
    world: World,
    harness: Harness<Doc>,
    scripted: Arc<Scripted>,
}

impl NodeRig {
    async fn open(answers: Vec<Answer>, threshold: u64) -> Result<Self, Box<dyn Error>> {
        let world = World::new()?;
        let harness = world.builder_with(vec![runner_tool("lookup")?]).build();
        harness
            .open(
                world.instance,
                world.turn_ref,
                Seed::empty(),
                Some(policy(threshold)?),
            )
            .await?;
        let rig = Self {
            world,
            harness,
            scripted: Scripted::new(false, answers)?,
        };
        rig.ask().await?;
        Ok(rig)
    }

    async fn ask(&self) -> Res {
        let id = entry_id()?;
        let message = br_llm_messages::HumanMessage::new(
            id,
            br_llm_messages::HumanId::from_uuid(uuid())?,
            vec![br_llm_messages::PlainBlock::Text(
                br_llm_messages::TextBlock::new(br_llm_messages::BlockId::from_uuid(uuid())?, ASK)?,
            )],
        )?;
        let turn = br_llm_messages::InputTurn::new(
            turn_id()?,
            vec![IncomingEntry::HumanMessage(message)],
        )?;
        self.harness
            .history()
            .add_input_turn(&self.world.thread, turn)
            .await?;
        Ok(())
    }

    fn node(&self) -> Result<ReactAgent<Doc>, Box<dyn Error>> {
        let label = AgentLabel::new("agent")?;
        let agents =
            MemoryAgentPort::new(&self.world.contract_record).with_agent(label, self.world.agent);
        let incoming = self.harness.incoming().ok_or("no incoming adapter")?;
        let ports = Ports::new(
            Arc::new(FixedThreadPort::new(
                &self.world.contract_record,
                self.world.thread,
            )),
            Arc::new(agents),
            self.harness.history(),
            self.harness.prompt(),
            self.harness.tools(),
        )
        .with_incoming(incoming);
        let client = self
            .harness
            .client(self.scripted.clone() as Arc<dyn Client>);
        let spec = ReactSpec {
            fallback: FallbackList::new(vec![ModelClient::new(
                client,
                ThinkingExpectation::NotExpected,
            )])?,
            outcome: Arc::new(Outcome),
            author: AuthorSource::Fixed(self.world.author.clone()),
        };
        let settings = Settings::new(
            StepLimit::new(20)?,
            Timeouts::new(Duration::from_secs(5), Duration::from_secs(5))?,
            WebAccess::Full,
        );
        Ok(ReactAgent::new("agent", ports, settings, spec))
    }

    /// Runs the node once on the instance the harness opened, until its first event.
    async fn run(&self) -> Result<Event<Doc>, Box<dyn Error>> {
        let node = self.node()?;
        let cancel = CancelToken::new();
        let instance = node.create(cancel.view(), self.world.instance).await?;
        let (input, mut events) = instance.into_parts();
        input.give(Input::new(Arc::new(State::create(Doc { n: 0 })?)))?;
        let event = tokio::time::timeout(Duration::from_secs(30), events.recv()).await??;
        Ok(event)
    }

    async fn conversation(&self) -> Result<Conversation, Box<dyn Error>> {
        Ok(self.harness.history().read(&self.world.thread).await?)
    }

    async fn close(&self) -> Result<Vec<CompactionReport>, Box<dyn Error>> {
        Ok(self
            .harness
            .close(self.world.instance, RunEnd::Completed)
            .await
            .into_result()?)
    }
}

fn rendered(request: &ClientRequest) -> Result<Vec<RenderedPart>, Box<dyn Error>> {
    Ok(render_history(request)?
        .messages()
        .iter()
        .flat_map(|message| message.parts().to_vec())
        .collect())
}

fn renders_ask(parts: &[RenderedPart]) -> bool {
    parts
        .iter()
        .any(|part| matches!(part, RenderedPart::Text(text) if text.contains(ASK)))
}

fn renders_summary(parts: &[RenderedPart]) -> bool {
    parts.iter().any(
        |part| matches!(part, RenderedPart::Compaction(compaction) if compaction.summary() == SUMMARY),
    )
}

fn entries(conversation: &Conversation) -> Vec<(usize, &TurnEntry)> {
    conversation
        .turns()
        .iter()
        .enumerate()
        .filter_map(|(at, turn)| match turn {
            Turn::AITurn(ai) => Some(ai.entries().iter().map(move |entry| (at, entry))),
            _ => None,
        })
        .flatten()
        .collect()
}

#[tokio::test]
async fn given_a_react_node_on_the_harness_when_a_tool_round_crosses_the_threshold_then_the_node_stores_the_compaction_in_its_open_ai_turn_after_the_results_and_the_next_request_starts_at_the_checkpoint()
-> Res {
    let rig = NodeRig::open(
        vec![
            Answer::ToolCallOf { usage: 2000 },
            text(SUMMARY, 5),
            text("done", 5),
        ],
        1000,
    )
    .await?;

    let event = rig.run().await?;

    assert!(matches!(event, Event::Result(1)), "{event:?}");
    let requests = rig.scripted.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].last_user_text().is_some());
    assert!(requests[1].tool_calls_forbidden());
    let conversation = rig.conversation().await?;
    let ai = entries(&conversation);
    let results = ai
        .iter()
        .position(|(_, entry)| matches!(entry, TurnEntry::RuntimeToolResults(_)))
        .ok_or("no tool results")?;
    let (results_turn, results_entry) = ai[results];
    let (turn, entry) = ai.get(results + 1).ok_or("nothing after the results")?;
    assert_eq!(*turn, results_turn, "the compaction is in the open AI turn");
    let TurnEntry::Compaction(stored) = entry else {
        return Err(format!("not a compaction: {entry:?}").into());
    };
    assert_eq!(stored.summary(), SUMMARY);
    assert_eq!(stored.covers_up_to(), results_entry.id());
    let first = rendered(&requests[0])?;
    let next = rendered(&requests[2])?;
    assert!(renders_ask(&first));
    assert!(!renders_ask(&next), "{next:?}");
    assert!(renders_summary(&next), "{next:?}");
    let again = rig
        .harness
        .incoming()
        .ok_or("no incoming adapter")?
        .items(&rig.world.context(), None, limit(64)?)
        .await?;
    assert!(again.items.iter().all(|item| compaction_of(item).is_none()));
    let reports = rig.close().await?;
    let [CompactionReport::Stored(report)] = reports.as_slice() else {
        return Err(format!("{reports:?}").into());
    };
    assert_eq!(report.entry, stored.id());
    assert_eq!(report.kind, SummaryKind::Text);
    Ok(())
}

#[tokio::test]
async fn given_a_react_node_on_the_harness_when_its_final_answer_crosses_the_threshold_then_the_compaction_is_stored_after_it_and_no_new_pass_starts()
-> Res {
    let rig = NodeRig::open(vec![text("the answer", 2000), text(SUMMARY, 5)], 1000).await?;

    let event = rig.run().await?;

    assert!(matches!(event, Event::Result(1)), "{event:?}");
    assert_eq!(rig.scripted.requests().len(), 2);
    let conversation = rig.conversation().await?;
    let last = conversation.turns().last().ok_or("no turn")?;
    let input = last
        .as_input()
        .ok_or("the last turn is not an input turn")?;
    let [IncomingEntry::Compaction(stored)] = input.entries() else {
        return Err(format!("{input:?}").into());
    };
    let reports = rig.close().await?;
    let [CompactionReport::Stored(report)] = reports.as_slice() else {
        return Err(format!("{reports:?}").into());
    };
    assert_eq!(report.entry, stored.id());
    Ok(())
}

/// The thread as a store keeps it when it makes its own closure entries: every turn closure
/// gets an id of the store, and the turns are folded again under the rules of br-llm-messages.
fn refolded_with_store_closures(
    conversation: &Conversation,
) -> Result<Conversation, Box<dyn Error>> {
    let mut stored = Conversation::new(conversation.id());
    for turn in conversation.turns() {
        let turn = match turn {
            Turn::AITurn(ai) => {
                let mut rebuilt =
                    br_llm_messages::AITurn::open(ai.id(), ai.agent(), ai.author().clone());
                for entry in ai.entries() {
                    let entry = match entry {
                        TurnEntry::TurnClosure(closure) => {
                            TurnEntry::TurnClosure(br_llm_messages::TurnClosure::new(
                                entry_id()?,
                                closure.reason().clone(),
                            ))
                        }
                        other => other.clone(),
                    };
                    rebuilt.push_entry(entry)?;
                }
                Turn::AITurn(rebuilt)
            }
            other => other.clone(),
        };
        stored.push_turn(turn)?;
    }
    Ok(stored)
}

#[tokio::test]
async fn given_a_final_answer_over_the_threshold_when_the_store_makes_its_own_closure_ids_then_the_stored_compaction_is_accepted_and_names_the_answer()
-> Res {
    let rig = NodeRig::open(vec![text("the answer", 2000), text(SUMMARY, 5)], 1000).await?;

    rig.run().await?;

    let conversation = rig.conversation().await?;
    let answer = entries(&conversation)
        .iter()
        .rev()
        .find_map(|(_, entry)| match entry {
            TurnEntry::ModelResponse(response) => Some(response.id()),
            _ => None,
        })
        .ok_or("no answer")?;
    let stored = refolded_with_store_closures(&conversation)?;
    let last = stored.turns().last().ok_or("no turn")?;
    let [IncomingEntry::Compaction(compaction)] =
        last.as_input().ok_or("not an input turn")?.entries()
    else {
        return Err("the last turn is not the compaction".into());
    };
    assert_eq!(compaction.covers_up_to(), answer);
    let reports = rig.close().await?;
    let [CompactionReport::Stored(report)] = reports.as_slice() else {
        return Err(format!("{reports:?}").into());
    };
    assert_eq!(report.covers_up_to, answer);
    Ok(())
}

#[tokio::test]
async fn given_a_closed_turn_whose_closure_follows_the_covered_answer_when_the_thread_is_projected_and_rendered_then_only_the_summary_stands_for_it()
-> Res {
    let rig = NodeRig::open(vec![text("the answer", 2000), text(SUMMARY, 5)], 1000).await?;
    rig.run().await?;
    let stored = refolded_with_store_closures(&rig.conversation().await?)?;

    let request = ClientRequest::new(
        None,
        stored.project_for(rig.world.agent),
        turn_id()?,
        entry_id()?,
        Vec::new(),
        br_llm_clients_core::OutputMode::Plain,
    )?;
    let parts = rendered(&request)?;

    assert!(renders_summary(&parts), "{parts:?}");
    assert!(!renders_ask(&parts), "{parts:?}");
    assert!(
        !parts
            .iter()
            .any(|part| matches!(part, RenderedPart::Text(text) if text.contains("the answer"))),
        "{parts:?}"
    );
    Ok(())
}
