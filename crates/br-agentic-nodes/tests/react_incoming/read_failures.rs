use std::time::Duration;

use br_graph_contract::Event;

use crate::common::*;
use crate::kit::*;
use crate::spy::{Items, Spy};

fn rig_with_noop() -> Rig {
    let (noop, _) = echo("noop");
    Rig::new().with_tools(vec![noop])
}

fn rounds(count: usize) -> Vec<Reply> {
    let mut replies: Vec<Reply> = (0..count).map(|_| Reply::call("noop")).collect();
    replies.push(Reply::text("done"));
    replies
}

fn names_of(rig: &Rig) -> Vec<&'static str> {
    names(&rig.record)
}

#[tokio::test(start_paused = true)]
async fn given_a_failing_first_read_when_the_agent_starts_then_the_run_goes_on_without_fault() {
    let rig = Rig::new();
    let spy = Spy::new(&rig);
    spy.plan_items(vec![Items::Fail]);
    let model = Scripted::new(vec![Reply::text("ok")]);
    let node = spied(&rig, &spy, &model);

    let update = Driver::result(&node).await;

    assert_eq!(update.text, "ok");
    assert_eq!(update.steps, Some(1));
}

#[tokio::test(start_paused = true)]
async fn given_a_first_read_that_fails_after_a_batch_when_the_agent_starts_then_it_stores_the_items_it_holds()
 {
    let rig = Rig::new();
    let spy = Spy::new(&rig);
    let (a, a_id) = human("kept-after-failure");
    spy.plan_items(vec![
        Items::Give(batch(vec![item(&a)], Some("c1"))),
        Items::Fail,
    ]);
    let model = Scripted::new(vec![Reply::text("ok")]);
    let node = spied(&rig, &spy, &model);

    Driver::result(&node).await;

    assert_eq!(count_of(&rig.conversation(), a_id), 1);
    assert!(history_text(&model.requests()[0]).contains("kept-after-failure"));
}

#[tokio::test(start_paused = true)]
async fn given_a_later_read_that_fails_when_the_next_boundary_comes_then_another_read_starts_and_its_item_is_stored()
 {
    let rig = rig_with_noop();
    let spy = Spy::new(&rig);
    let (x, x_id) = human("arrives-after-a-failed-read");
    spy.plan_items(vec![
        Items::Give(empty_batch()),
        Items::Fail,
        Items::Give(batch(vec![item(&x)], None)),
    ]);
    let model = Scripted::new(rounds(3));
    let node = spied(&rig, &spy, &model);

    let update = Driver::result(&node).await;

    assert_eq!(update.text, "done");
    assert_eq!(count_of(&rig.conversation(), x_id), 1);
}

#[tokio::test(start_paused = true)]
async fn given_a_read_at_a_boundary_that_never_ends_when_the_tool_run_ends_then_no_model_call_follows()
 {
    let rig = rig_with_noop();
    let spy = Spy::new(&rig);
    spy.plan_items(vec![Items::Pass, Items::Hang]);
    let model = Scripted::new(rounds(1));
    let node = spied(&rig, &spy, &model);
    let mut driver = Driver::start(&node).await;
    driver.give();

    let event = tokio::time::timeout(Duration::from_secs(1000), driver.event()).await;

    assert!(
        event.is_err(),
        "the instance ended while its read was running"
    );
    assert_eq!(model.calls(), 1);
    assert_eq!(spy.reads(), 2);
}

#[tokio::test(start_paused = true)]
async fn given_a_read_after_the_final_response_that_never_ends_when_the_pass_ends_then_the_outcome_waits_for_the_read()
 {
    let rig = Rig::new();
    let spy = Spy::new(&rig);
    spy.plan_items(vec![Items::Pass, Items::Hang]);
    let model = Scripted::new(vec![Reply::text("ok")]);
    let node = spied(&rig, &spy, &model);
    let mut driver = Driver::start(&node).await;
    driver.give();

    let event = tokio::time::timeout(Duration::from_secs(1000), driver.event()).await;

    assert!(
        event.is_err(),
        "the instance ended while its read was running"
    );
    assert_eq!(model.calls(), 1);
    assert_eq!(rig.outcome.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn given_a_read_at_a_boundary_when_the_instance_is_cancelled_then_the_read_is_dropped_and_no_model_call_follows()
 {
    let rig = rig_with_noop();
    let spy = Spy::new(&rig);
    spy.plan_items(vec![Items::Pass, Items::Hang]);
    let model = Scripted::new(rounds(1));
    let node = spied(&rig, &spy, &model);
    let mut driver = Driver::start(&node).await;
    driver.give();
    tokio::time::sleep(Duration::from_millis(100)).await;

    driver.cancel.handle().trigger();
    let event = driver.event().await;
    settle().await;

    assert!(matches!(event, Event::Cancelled));
    assert_eq!(model.calls(), 1);
    assert_eq!(spy.dropped_reads(), 1);
}

#[tokio::test(start_paused = true)]
async fn given_reads_that_end_when_the_instance_ends_then_no_read_is_left_running() {
    let rig = rig_with_noop();
    let spy = Spy::new(&rig);
    let model = Scripted::new(rounds(2));
    let node = spied(&rig, &spy, &model);

    Driver::result(&node).await;
    settle().await;

    assert_eq!(spy.dropped_reads(), 0);
    assert_eq!(spy.peak_reads(), 1);
}
