//! The Compaction rules of a ReAct agent, with the scripted mock client of the
//! client library family (`br-llm-clients-mock`) as the model.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use br_agentic_contract::{EntryItem, IncomingPort};
use br_agentic_nodes::{AuthorSource, FallbackList, ModelClient, ReactAgent, ThinkingExpectation};
use br_llm_clients_core::{
    CacheRequirement, ClientSettings, MaxOutputTokens, ReasoningLevel, RenderedPart, render_history,
};
use br_llm_clients_mock::{Capabilities, CapabilitiesSpec, MockClient, Reply, ReplySource};
use br_llm_messages::ModelName;

use crate::common::*;
use crate::compaction::{
    COVERED, SUMMARY, compaction, first_entry, is_compaction_only_input, rig_with_covered_start,
};
use crate::kit::count_of;

fn mock() -> MockClient {
    MockClient::new(
        ClientSettings::new(
            ModelName::new("mock").unwrap(),
            ReasoningLevel::Off,
            CacheRequirement::NotRequired,
            MaxOutputTokens::new(1024).unwrap(),
        ),
        Capabilities::new(CapabilitiesSpec::everything()).unwrap(),
    )
}

/// Pushes `replies` in order; on the first call, the reply is served after
/// `item` is delivered to the agent, as if it arrived while the model ran.
fn script_delivering(model: &MockClient, rig: &Rig, item: EntryItem, replies: Vec<Reply>) {
    let incoming = rig.incoming.clone();
    let agent = rig.agent;
    let served = Arc::new(AtomicUsize::new(0));
    let replies = Arc::new(replies);
    for _ in 0..replies.len() {
        let (incoming, item, served, replies) = (
            incoming.clone(),
            item.clone(),
            served.clone(),
            replies.clone(),
        );
        model.push_reply(ReplySource::function(move |_| {
            let at = served.fetch_add(1, Ordering::SeqCst);
            if at == 0 {
                incoming.deliver_entry(agent, item.clone());
            }
            Ok(replies[at].clone())
        }));
    }
}

fn node(rig: &Rig, model: &MockClient) -> ReactAgent<Doc> {
    let client = ModelClient::new(Arc::new(model.clone()), ThinkingExpectation::NotExpected);
    let mut spec = rig.react_spec(FallbackList::new(vec![client]).unwrap());
    spec.author = AuthorSource::Fixed(author("Agent"));
    let incoming: Arc<dyn IncomingPort> = rig.incoming.clone();
    ReactAgent::new(
        "agent",
        rig.ports().with_incoming(incoming),
        rig.settings.clone(),
        spec,
    )
}

fn rendered_text(model: &MockClient, call: usize) -> (String, bool) {
    let rendered = render_history(model.log()[call].request()).unwrap();
    let has_compaction = rendered
        .messages()
        .iter()
        .flat_map(|message| message.parts().iter())
        .any(|part| matches!(part, RenderedPart::Compaction { .. }));
    (format!("{rendered:?}"), has_compaction)
}

#[tokio::test(start_paused = true)]
async fn given_the_mock_model_and_a_compaction_that_arrives_during_a_tool_step_when_the_tool_run_ends_then_the_next_call_renders_the_summary_and_not_the_covered_entry()
 {
    let rig = rig_with_covered_start(20);
    let (item, id) = compaction(rig.agent, first_entry(&rig));
    let model = mock();
    script_delivering(
        &model,
        &rig,
        item,
        vec![
            Reply::tool_call("noop", "{}").build().unwrap(),
            Reply::text("done").build().unwrap(),
        ],
    );

    let update = Driver::result(&node(&rig, &model)).await;

    assert_eq!(update.steps, Some(2));
    assert_eq!(update.text, "done");
    assert_eq!(model.calls(), 2);
    assert!(rig.incoming.is_read(rig.agent, id));
    let (first, _) = rendered_text(&model, 0);
    assert!(first.contains(COVERED), "{first}");
    let (second, has_compaction) = rendered_text(&model, 1);
    assert!(has_compaction, "{second}");
    assert!(second.contains(SUMMARY), "{second}");
    assert!(!second.contains(COVERED), "{second}");
}

#[tokio::test(start_paused = true)]
async fn given_the_mock_model_and_a_compaction_that_arrives_during_the_last_step_when_the_final_response_ends_the_pass_then_it_is_stored_and_no_new_call_is_made()
 {
    let rig = rig_with_covered_start(20);
    let (item, id) = compaction(rig.agent, first_entry(&rig));
    let model = mock();
    script_delivering(
        &model,
        &rig,
        item,
        vec![Reply::text("the answer").build().unwrap()],
    );

    let update = Driver::result(&node(&rig, &model)).await;

    assert_eq!(update.steps, Some(1));
    assert_eq!(update.text, "the answer");
    assert_eq!(model.calls(), 1);
    let conversation = rig.conversation();
    assert!(is_compaction_only_input(
        conversation.turns().last().unwrap()
    ));
    assert_eq!(count_of(&conversation, id), 1);
    assert!(rig.incoming.is_read(rig.agent, id));
}
