use br_agentic_contract::{EntryItem, Judgement};
use br_llm_messages::{Compaction, EntryId, IncomingEntry};

use crate::common::*;
use crate::kit::*;
use crate::view::*;

const SUMMARY: &str = "marker-summary-of-the-start";

fn first_entry(rig: &Rig) -> EntryId {
    rig.conversation().turns()[0].as_input().unwrap().entries()[0].id()
}

/// A Compaction of the generator that covers the first entry of the thread, and
/// a function that delivers it to the generator.
fn compaction_item(rig: &Rig) -> (EntryId, impl Fn() + Send + Sync + 'static) {
    let compaction = Compaction::new(entry_id(), rig.generator, SUMMARY, first_entry(rig)).unwrap();
    let id = compaction.id();
    let item = EntryItem::new(IncomingEntry::from(compaction)).unwrap();
    let incoming = rig.incoming.clone();
    let agent = rig.generator;
    (id, move || incoming.deliver_entry(agent, item.clone()))
}

#[tokio::test(start_paused = true)]
async fn given_a_restored_final_response_when_the_read_at_start_gives_a_compaction_then_it_is_stored_under_the_generator_and_the_first_pass_runs()
 {
    let mut rig = Rig::new().with_incoming();
    restore_final(&mut rig, "restored");
    let (id, deliver) = compaction_item(&rig);
    deliver();
    let generator = Scripted::new(vec![Reply::text("d1")]);
    let critic = Scripted::new(vec![Reply::answer(true, "")]);
    let node = build(&rig, one(&generator), one(&critic), 3, Setup::default());

    let update = outcome_of(&node).await;

    assert_eq!(
        timeline(&rig),
        vec![
            "in:start",
            "generator[Completed]:restored",
            &format!("compaction:{SUMMARY}"),
            "generator[Completed]:d1",
        ]
    );
    assert!(rig.incoming.is_read(rig.generator, id));
    assert_eq!(generator.calls(), 1);
    assert_eq!(update.iterations, Some(1));
    assert_eq!(update.judgement, Some(Judgement::Validated));
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_that_arrives_during_the_critic_call_when_the_critic_validates_then_it_is_stored_and_a_new_pass_starts_from_the_checkpoint()
 {
    let rig = Rig::new().with_incoming().with_step_limit(2);
    let (id, deliver) = compaction_item(&rig);
    let generator = Scripted::new(vec![Reply::text("d1"), Reply::text("d2")]);
    let critic = Scripted::new(vec![Reply::answer(true, ""), Reply::answer(true, "")]);
    deliver_on(&critic, 1, deliver);
    let node = build(&rig, one(&generator), one(&critic), 5, Setup::default());

    let update = outcome_of(&node).await;

    assert_eq!(
        timeline(&rig),
        vec![
            "in:start",
            "generator[Completed]:d1",
            &format!("compaction:{SUMMARY}"),
            "generator[Completed]:d2",
        ]
    );
    assert!(rig.incoming.is_read(rig.generator, id));
    assert_eq!(update.iterations, Some(2));
    let second = generator.requests()[1].clone();
    let seen = format!("{:?}", second.history());
    assert!(seen.contains(SUMMARY), "{seen}");
}

#[tokio::test(start_paused = true)]
async fn given_a_compaction_of_the_generator_in_the_thread_when_the_critic_is_called_then_its_projection_holds_no_compaction()
 {
    let rig = Rig::new().with_incoming().with_step_limit(2);
    let (_, deliver) = compaction_item(&rig);
    let generator = Scripted::new(vec![Reply::text("d1"), Reply::text("d2")]);
    let critic = Scripted::new(vec![Reply::answer(true, ""), Reply::answer(true, "")]);
    deliver_on(&critic, 1, deliver);
    let node = build(&rig, one(&generator), one(&critic), 5, Setup::default());

    outcome_of(&node).await;

    let requests = critic.requests();
    assert_eq!(requests.len(), 2);
    let seen = format!("{:?}", requests[1].history());
    assert!(!seen.contains(SUMMARY), "{seen}");
    assert!(seen.contains("d2"), "{seen}");
}

#[tokio::test(start_paused = true)]
async fn given_a_rejection_when_a_compaction_is_stored_at_the_start_of_the_next_pass_then_the_round_counter_does_not_go_back_to_the_first_ladder_entry()
 {
    let rig = Rig::new().with_incoming();
    let (id, deliver) = compaction_item(&rig);
    let generator = Scripted::new(vec![Reply::text("d1"), Reply::text("d2")]);
    let first = Scripted::new(vec![Reply::answer(false, "m1")]);
    let second = Scripted::new(vec![Reply::answer(true, "")]);
    deliver_on(&first, 1, deliver);
    let node = build(
        &rig,
        one(&generator),
        rungs(&[&first, &second]),
        3,
        Setup::default(),
    );

    let update = outcome_of(&node).await;

    assert_eq!(calls_of(&[&first, &second]), vec![1, 1]);
    assert_eq!(count(&rig, "incoming_mark_read"), 1);
    assert!(rig.incoming.is_read(rig.generator, id));
    assert_eq!(update.judgement, Some(Judgement::Validated));
}
