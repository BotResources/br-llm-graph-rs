//! The declaration drives the shape of the critic answer only.

use std::sync::Arc;

use br_llm_clients_core::{ClientRequest, OutputMode, ParameterKind};

use crate::pair::Pair;
use crate::prelude::*;

/// The name, kind, required flag and description of a field.
type Field = (String, ParameterKind, bool, String);

fn fields(request: &ClientRequest) -> Vec<Field> {
    match request.output() {
        OutputMode::Structured(shape) => shape
            .parameters()
            .iter()
            .map(|parameter| {
                (
                    parameter.name().to_owned(),
                    parameter.kind().clone(),
                    parameter.is_required(),
                    parameter.description().to_owned(),
                )
            })
            .collect(),
        other => panic!("the request does not ask for a structured reply: {other:?}"),
    }
}

fn names(fields: &[Field]) -> Vec<&str> {
    fields.iter().map(|(name, ..)| name.as_str()).collect()
}

async fn shape_asked_of(expectation: ThinkingExpectation, critic: &Arc<Scripted>) -> Vec<Field> {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("draft")]);
    let entry = FallbackList::from(ModelClient::new(critic.clone(), expectation));
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    Driver::result(&node).await;

    let requests = critic.requests();
    assert_eq!(requests.len(), 1);
    fields(&requests[0])
}

#[tokio::test(start_paused = true)]
async fn given_an_expected_client_when_the_critic_is_called_then_the_shape_is_exactly_the_two_required_keys()
 {
    let critic = Scripted::new(vec![Reply::answer(true, "")]);

    let asked = shape_asked_of(ThinkingExpectation::Expected, &critic).await;

    assert_eq!(names(&asked), ["is_validated", "message"]);
    assert_eq!(asked[0].1, ParameterKind::Boolean);
    assert_eq!(asked[1].1, ParameterKind::String);
    assert!(asked.iter().all(|(_, _, required, _)| *required));
}

#[tokio::test(start_paused = true)]
async fn given_a_not_expected_client_when_the_critic_is_called_then_the_shape_starts_with_a_required_thinking_string_for_a_chain_of_thought()
 {
    let critic = Scripted::new(vec![Reply::answer(true, "")]);

    let asked = shape_asked_of(ThinkingExpectation::NotExpected, &critic).await;

    assert_eq!(names(&asked), ["thinking", "is_validated", "message"]);
    assert_eq!(
        asked[0],
        (
            "thinking".to_owned(),
            ParameterKind::String,
            true,
            "Your chain of thought: think about the work before you judge it.".to_owned()
        )
    );
}

#[tokio::test(start_paused = true)]
async fn given_an_expected_critic_when_it_rejects_without_thinking_block_then_the_loop_goes_on_and_every_request_has_the_two_keys()
 {
    let rig = Rig::new();
    let generator = Scripted::new(vec![Reply::text("one"), Reply::text("two")]);
    let critic = Scripted::new(vec![
        Reply::answer(false, "improve"),
        Reply::answer(true, ""),
    ]);
    let entry = FallbackList::from(thinking_client(&critic));
    let node = Pair::ladders(&rig, one(&generator), ladder(vec![entry])).build();

    let update = Driver::result(&node).await;

    assert_eq!(update.judgement, Some(Judgement::Validated));
    assert_eq!((generator.calls(), critic.calls()), (2, 2));
    for request in &critic.requests() {
        assert_eq!(names(&fields(request)), ["is_validated", "message"]);
    }
}
