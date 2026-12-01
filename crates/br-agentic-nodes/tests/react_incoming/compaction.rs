use br_agentic_contract::EntryItem;
use br_llm_messages::{
    AgentId, Compaction, ConversationId, EntryId, IncomingEntry, Turn, TurnEntry,
};

use crate::common::*;
use crate::kit::*;

pub const COVERED: &str = "marker-covered-by-the-summary";
pub const SUMMARY: &str = "marker-summary-of-the-start";

pub fn rig_with_covered_start(limit: u32) -> Rig {
    let id = ConversationId::from_uuid(uuid()).unwrap();
    let (noop, _) = echo("noop");
    Rig::with_conversation(id, conversation_with(id, COVERED))
        .with_tools(vec![noop])
        .with_step_limit(limit)
}

pub fn first_entry(rig: &Rig) -> EntryId {
    rig.conversation().turns()[0].as_input().unwrap().entries()[0].id()
}

pub fn compaction(agent: AgentId, covers_up_to: EntryId) -> (EntryItem, EntryId) {
    let compaction = Compaction::new(entry_id(), agent, SUMMARY, covers_up_to).unwrap();
    let id = compaction.id();
    (EntryItem::new(IncomingEntry::from(compaction)).unwrap(), id)
}

fn deliver_compaction(rig: &Rig) -> EntryId {
    let (item, id) = compaction(rig.agent, first_entry(rig));
    rig.incoming.deliver_entry(rig.agent, item);
    id
}

pub fn is_compaction_only_input(turn: &Turn) -> bool {
    turn.as_input().is_some_and(|input| {
        input
            .entries()
            .iter()
            .all(|entry| matches!(entry, IncomingEntry::Compaction(_)))
    })
}

async fn first_run(rig: &Rig, replies: Vec<Reply>) {
    let model = Scripted::new(replies);
    let node = plain(rig, &model, "Agent");
    Driver::result(&node).await;
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_waiting_at_start_when_the_agent_starts_then_it_is_stored_in_a_new_input_turn_marked_as_read_and_the_first_step_starts_at_the_checkpoint()
 {
    let rig = rig_with_covered_start(20);
    let id = deliver_compaction(&rig);
    let model = Scripted::new(vec![Reply::text("done")]);
    let node = plain(&rig, &model, "Agent");

    let update = Driver::result(&node).await;

    let conversation = rig.conversation();
    assert!(is_compaction_only_input(&conversation.turns()[1]));
    assert_eq!(count_of(&conversation, id), 1);
    assert!(rig.incoming.is_read(rig.agent, id));
    let first = history_text(&model.requests()[0]);
    assert!(!first.contains(COVERED), "{first}");
    assert!(first.contains(SUMMARY), "{first}");
    assert_eq!(update.steps, Some(1));
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_that_arrives_during_a_step_when_its_tool_run_ends_then_it_is_stored_in_the_open_ai_turn_after_the_results_and_the_next_step_starts_at_the_checkpoint()
 {
    let rig = rig_with_covered_start(20);
    let (item, id) = compaction(rig.agent, first_entry(&rig));
    let incoming = rig.incoming.clone();
    let agent = rig.agent;
    let model = Scripted::new(vec![Reply::call("noop"), Reply::text("done")]);
    on_nth_call(&model, 1, move || {
        incoming.deliver_entry(agent, item.clone())
    });
    let node = plain(&rig, &model, "Agent");

    let update = Driver::result(&node).await;

    let conversation = rig.conversation();
    let turn = ai_turns(&conversation)[0];
    let results_id = results(turn)[0].id();
    assert_eq!(
        position_of(&conversation, id),
        position_of(&conversation, results_id).map(|at| at + 1)
    );
    assert!(matches!(
        turn.entries().iter().find(|entry| entry.id() == id),
        Some(TurnEntry::Compaction(_))
    ));
    assert!(rig.incoming.is_read(rig.agent, id));
    let requests = model.requests();
    assert!(history_text(&requests[0]).contains(COVERED));
    assert!(!history_text(&requests[1]).contains(COVERED));
    assert!(history_text(&requests[1]).contains(SUMMARY));
    assert_eq!(update.steps, Some(2));
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_that_arrives_during_the_last_step_when_the_final_response_ends_the_pass_then_it_is_stored_and_marked_and_no_new_pass_starts()
 {
    let rig = rig_with_covered_start(20);
    let (item, id) = compaction(rig.agent, first_entry(&rig));
    let incoming = rig.incoming.clone();
    let agent = rig.agent;
    let model = Scripted::new(vec![Reply::text("the answer")]);
    on_nth_call(&model, 1, move || {
        incoming.deliver_entry(agent, item.clone())
    });
    let node = plain(&rig, &model, "Agent");

    let update = Driver::result(&node).await;

    let conversation = rig.conversation();
    assert!(is_compaction_only_input(
        conversation.turns().last().unwrap()
    ));
    assert_eq!(count_of(&conversation, id), 1);
    assert!(rig.incoming.is_read(rig.agent, id));
    assert_eq!(model.calls(), 1);
    assert_eq!(update.steps, Some(1));
    assert_eq!(update.text, "the answer");
    assert_eq!(ai_turns(&conversation).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_and_a_human_message_that_arrive_during_the_last_step_when_the_final_response_ends_the_pass_then_both_are_stored_and_a_new_pass_answers()
 {
    let rig = rig_with_covered_start(20);
    let (item, compaction_id) = compaction(rig.agent, first_entry(&rig));
    let (message, message_id) = human("marker-a-new-request");
    let incoming = rig.incoming.clone();
    let agent = rig.agent;
    let model = Scripted::new(vec![Reply::text("one"), Reply::text("two")]);
    on_nth_call(&model, 1, move || {
        incoming.deliver_entry(agent, item.clone());
        incoming.deliver_entry(agent, message.clone());
    });
    let node = plain(&rig, &model, "Agent");

    let update = Driver::result(&node).await;

    let conversation = rig.conversation();
    assert_eq!(count_of(&conversation, compaction_id), 1);
    assert_eq!(count_of(&conversation, message_id), 1);
    assert_eq!(update.steps, Some(2));
    assert_eq!(update.text, "two");
    let second = history_text(&model.requests()[1]);
    assert!(second.contains("marker-a-new-request"));
    assert!(!second.contains(COVERED));
}

#[tokio::test(start_paused = true)]
async fn given_a_restart_on_a_final_response_when_the_read_at_start_gives_only_a_compaction_then_it_is_stored_and_marked_and_the_agent_ends_with_no_step()
 {
    let rig = rig_with_covered_start(20);
    first_run(&rig, vec![Reply::text("first answer")]).await;
    let id = deliver_compaction(&rig);
    let second = Scripted::new(Vec::new());
    let node = plain(&rig, &second, "Agent");

    let update = Driver::result(&node).await;

    assert_eq!(update.text, "first answer");
    assert_eq!(update.steps, Some(0));
    assert!(!update.step_limit);
    assert_eq!(second.calls(), 0);
    let conversation = rig.conversation();
    assert!(is_compaction_only_input(
        conversation.turns().last().unwrap()
    ));
    assert!(rig.incoming.is_read(rig.agent, id));
}

#[tokio::test(start_paused = true)]
async fn given_a_restart_on_a_budget_exhausted_turn_when_the_read_at_start_gives_only_a_compaction_then_the_agent_ends_with_no_step_and_the_flag_set()
 {
    let rig = rig_with_covered_start(1);
    first_run(&rig, vec![Reply::text("first answer")]).await;
    let follow = Scripted::new(vec![Reply::call("noop")]);
    let (ask, _) = human("marker-ask-again");
    rig.incoming.deliver_entry(rig.agent, ask);
    Driver::result(&plain(&rig, &follow, "Agent")).await;
    let id = deliver_compaction(&rig);
    let third = Scripted::new(Vec::new());
    let node = plain(&rig, &third, "Agent");

    let update = Driver::result(&node).await;

    assert_eq!(update.steps, Some(0));
    assert!(update.step_limit);
    assert_eq!(third.calls(), 0);
    assert!(rig.incoming.is_read(rig.agent, id));
}

#[tokio::test(start_paused = true)]
async fn given_a_restart_on_a_final_response_when_the_read_at_start_gives_a_compaction_and_a_human_message_then_a_step_answers_from_the_checkpoint()
 {
    let rig = rig_with_covered_start(20);
    first_run(&rig, vec![Reply::text("first answer")]).await;
    deliver_compaction(&rig);
    let (message, _) = human("marker-after-the-restart");
    rig.incoming.deliver_entry(rig.agent, message);
    let second = Scripted::new(vec![Reply::text("second answer")]);
    let node = plain(&rig, &second, "Agent");

    let update = Driver::result(&node).await;

    assert_eq!(update.text, "second answer");
    assert_eq!(update.steps, Some(1));
    let history = history_text(&second.requests()[0]);
    assert!(history.contains("marker-after-the-restart"));
    assert!(!history.contains(COVERED));
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_stored_after_a_tool_run_when_the_next_request_is_rendered_by_the_client_library_then_it_holds_the_summary_and_not_the_covered_entry()
 {
    let rig = rig_with_covered_start(20);
    let (item, _) = compaction(rig.agent, first_entry(&rig));
    let incoming = rig.incoming.clone();
    let agent = rig.agent;
    let model = Scripted::new(vec![Reply::call("noop"), Reply::text("done")]);
    on_nth_call(&model, 1, move || {
        incoming.deliver_entry(agent, item.clone())
    });
    let node = plain(&rig, &model, "Agent");

    Driver::result(&node).await;

    let rendered = br_llm_clients_core::render_history(&model.requests()[1]).unwrap();
    let parts: Vec<_> = rendered
        .messages()
        .iter()
        .flat_map(|message| message.parts().iter())
        .collect();
    assert!(
        parts
            .iter()
            .any(|part| matches!(part, br_llm_clients_core::RenderedPart::Compaction { .. })),
        "{rendered:?}"
    );
    let text = format!("{rendered:?}");
    assert!(text.contains(SUMMARY), "{text}");
    assert!(!text.contains(COVERED), "{text}");
}
