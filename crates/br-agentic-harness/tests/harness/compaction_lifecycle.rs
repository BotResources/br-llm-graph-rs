use br_agentic_harness::{
    CompactionPolicy, ContextTokens, Instructions, Keep, RunEnd, RunLifecycle,
};
use br_agentic_harness_contract::{FreshReason, Seed, StartKind};

use crate::common::*;

fn policy(keep: Keep) -> Result<CompactionPolicy, Box<dyn std::error::Error>> {
    Ok(
        CompactionPolicy::new(Instructions::new("Summarize the conversation.")?)
            .with_threshold(ContextTokens::new(100))
            .with_keep(keep),
    )
}

#[tokio::test]
async fn given_a_policy_whose_keep_is_not_zero_when_the_run_opens_then_it_is_refused_no_box_is_opened_and_a_later_open_is_accepted()
-> Res {
    let world = World::new()?;
    let harness = world.full().build();

    let refused = harness
        .open(
            world.instance,
            world.turn_ref,
            Seed::empty(),
            Some(policy(Keep::Messages(2))?),
        )
        .await;

    assert!(
        matches!(refused, Err(ref error) if error.is_refusal()),
        "{refused:?}"
    );
    assert!(world.record.calls().is_empty());
    harness
        .open(
            world.instance,
            world.turn_ref,
            Seed::empty(),
            Some(policy(Keep::Messages(0))?),
        )
        .await?;
    harness
        .close(world.instance, RunEnd::Completed)
        .await
        .into_result()?;
    Ok(())
}

#[tokio::test]
async fn given_a_runner_with_no_sandbox_port_when_a_run_opens_with_a_policy_then_the_start_is_fresh_and_close_gives_no_report()
-> Res {
    for end in [RunEnd::Completed, RunEnd::Failed, RunEnd::Cancelled] {
        let world = World::new()?;
        let harness = world.builder().build();

        let start = harness
            .open(
                world.instance,
                world.turn_ref,
                Seed::empty(),
                Some(policy(Keep::default())?),
            )
            .await?;
        let closed = harness.close(world.instance, end).await;

        assert_eq!(start, StartKind::Fresh(FreshReason::NoSaveEver));
        assert!(closed.failure.is_none());
        assert!(closed.reports.is_empty());
        assert!(world.record.calls().is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn given_a_run_with_no_sandbox_port_that_is_open_when_the_instance_opens_again_then_it_is_refused_until_it_is_closed()
-> Res {
    let world = World::new()?;
    let harness = world.builder().build();
    world.open(&harness).await?;

    let again = world.open(&harness).await;
    harness
        .close(world.instance, RunEnd::Completed)
        .await
        .into_result()?;
    let after_close = world.open(&harness).await;

    assert!(
        matches!(again, Err(ref error) if error.is_refusal()),
        "{again:?}"
    );
    assert!(after_close.is_ok(), "{after_close:?}");
    Ok(())
}

#[tokio::test]
async fn given_a_close_that_fails_when_the_run_ends_then_close_still_gives_the_reports_and_the_failure()
-> Res {
    let world = World::new()?;
    let harness = world.full().build();
    world.open(&harness).await?;
    world.sandbox.fail_save(&world.turn_ref);

    let closed = harness.close(world.instance, RunEnd::Completed).await;

    assert!(closed.failure.is_some());
    assert!(closed.reports.is_empty());
    Ok(())
}
