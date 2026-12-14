//! No answer of the critic is checked for a thinking block: a model that
//! reasons natively may give none, and its answer is used.

use crate::pair::Pair;
use crate::prelude::*;

#[tokio::test(start_paused = true)]
async fn given_a_client_expected_to_think_when_the_critic_answers_without_thinking_block_then_the_answer_is_used_and_the_next_client_is_not_called()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("draft")]);
    let quick = Scripted::new(vec![Reply::answer(true, "")]);
    let next = Scripted::new(vec![Reply::answer(true, "")]);
    let entry = FallbackList::new(vec![thinking_client(&quick), client(&next)]).unwrap();
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
    assert_eq!((quick.calls(), next.calls()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn given_the_only_client_expected_to_think_when_the_critic_answers_without_thinking_block_then_the_instance_validates()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("draft")]);
    let quick = Scripted::new(vec![Reply::answer(true, "")]);
    let entry = FallbackList::from(thinking_client(&quick));
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
    assert_eq!(quick.calls(), 1);
}

#[tokio::test(start_paused = true)]
async fn given_a_client_expected_to_think_when_the_critic_answers_with_a_thinking_block_then_the_answer_is_used()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("draft")]);
    let thoughtful = Scripted::new(vec![Reply::thinking(Reply::answer(true, ""))]);
    let entry = FallbackList::from(thinking_client(&thoughtful));
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
}

#[tokio::test(start_paused = true)]
async fn given_a_client_not_expected_to_think_when_the_critic_answers_with_a_thinking_block_then_the_answer_is_used()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("draft")]);
    let critic = Scripted::new(vec![Reply::thinking(Reply::answer(true, ""))]);
    let node = Pair::new(&rig, &generator, &critic).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
}

#[tokio::test(start_paused = true)]
async fn given_a_second_round_when_the_only_critic_client_expected_to_think_answers_without_thinking_block_then_its_answer_is_used()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("one"), Reply::text("two")]);
    let moody = Scripted::new(vec![
        Reply::thinking(Reply::answer(false, "improve")),
        Reply::answer(true, ""),
    ]);
    let entry = FallbackList::from(thinking_client(&moody));
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
    assert_eq!(moody.calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn given_a_generator_client_expected_to_think_when_its_first_step_has_no_thinking_block_then_its_draft_is_judged_and_the_next_client_is_not_called()
 {
    let rig = Rig::new();
    let quick = Scripted::new(vec![Reply::text("draft")]);
    let next = Scripted::new(vec![Reply::text("never")]);
    let generator = FallbackList::new(vec![thinking_client(&quick), client(&next)]).unwrap();
    let critic = Scripted::new(vec![Reply::answer(true, "")]);
    let node = Pair::ladders(&rig, ladder(vec![generator]), one(&critic)).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
    assert_eq!((quick.calls(), next.calls(), critic.calls()), (1, 0, 1));
}
