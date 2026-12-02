use br_agentic_contract::PortError;
use br_agentic_harness_contract::{
    Closed, CompactOrder, CompactionPolicy, CompactionReport, ContextTokens, Instructions, Keep,
    NotMadeReason,
};

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn given_a_blank_base_instruction_when_the_instructions_are_built_then_they_are_refused() {
    assert!(Instructions::new("").is_err());
    assert!(Instructions::new(" \n\t").is_err());
    assert!(Instructions::new("Summarize the conversation.").is_ok());
}

#[test]
fn given_instructions_when_a_custom_instruction_is_added_then_the_base_stays_and_the_custom_is_kept_apart()
-> Res {
    let instructions = Instructions::new("Summarize.")?.with_custom("Keep the figures.");

    assert_eq!(instructions.base(), "Summarize.");
    assert_eq!(instructions.custom(), Some("Keep the figures."));
    Ok(())
}

#[test]
fn given_instructions_when_a_blank_custom_instruction_is_added_then_there_is_no_custom_instruction()
-> Res {
    let instructions = Instructions::new("Summarize.")?.with_custom("  ");

    assert_eq!(instructions.custom(), None);
    Ok(())
}

#[test]
fn given_a_new_policy_when_it_is_read_then_it_has_no_threshold_and_keeps_zero_messages() -> Res {
    let policy = CompactionPolicy::new(Instructions::new("Summarize.")?);

    assert_eq!(policy.threshold(), None);
    assert_eq!(policy.keep(), Keep::Messages(0));
    assert_eq!(Keep::default(), Keep::Messages(0));
    assert!(policy.keep().is_zero());
    assert_eq!(policy.instructions().base(), "Summarize.");
    Ok(())
}

#[test]
fn given_a_policy_when_a_threshold_and_a_keep_are_set_then_it_holds_them() -> Res {
    let policy = CompactionPolicy::new(Instructions::new("Summarize.")?)
        .with_threshold(ContextTokens::new(150_000))
        .with_keep(Keep::Messages(4));

    assert_eq!(policy.threshold(), Some(ContextTokens::new(150_000)));
    assert_eq!(policy.threshold().map(ContextTokens::get), Some(150_000));
    assert_eq!(ContextTokens::from(150_000), ContextTokens::new(150_000));
    assert_eq!(policy.keep(), Keep::Messages(4));
    assert!(!policy.keep().is_zero());
    Ok(())
}

#[test]
fn given_an_order_when_it_is_read_then_it_holds_the_instructions_only() -> Res {
    let order = CompactOrder::new(Instructions::new("Summarize.")?.with_custom("Be short."));

    assert_eq!(order.instructions().base(), "Summarize.");
    assert_eq!(order.instructions().custom(), Some("Be short."));
    Ok(())
}

#[test]
fn given_a_close_with_reports_and_a_failure_when_it_is_read_then_the_reports_stay_with_the_failure()
{
    let closed = Closed::new(
        vec![CompactionReport::NotMade {
            reason: NotMadeReason::OutputExhausted,
        }],
        Some(PortError::refused("save refused")),
    );

    assert_eq!(closed.reports.len(), 1);
    assert!(closed.failure.is_some());
    assert!(closed.into_result().is_err());
    assert!(matches!(Closed::default().into_result(), Ok(reports) if reports.is_empty()));
}
