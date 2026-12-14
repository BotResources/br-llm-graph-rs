use std::sync::Arc;

use br_agentic_contract::AgentLabel;
use br_agentic_harness::{
    CompactOrder, CompactionOrderCall, CompactionReport, Instructions, NotMadeReason, SummaryKind,
};
use br_llm_clients_core::Client;
use br_llm_messages::{TurnEntry, TurnId};

use crate::common::*;
use crate::compaction_rig::*;

fn order() -> Result<CompactOrder, Box<dyn std::error::Error>> {
    Ok(CompactOrder::new(
        Instructions::new(BASE)?.with_custom("Keep every figure."),
    ))
}

async fn rig_with_a_reply(answers: Vec<Answer>) -> Result<Rig, Box<dyn std::error::Error>> {
    let mut all = vec![text("the report", 500)];
    all.extend(answers);
    let rig = Rig::open(false, all, None).await?;
    rig.step().await?;
    Ok(rig)
}

async fn compact(rig: &Rig, turn: TurnId) -> Result<CompactionReport, Box<dyn std::error::Error>> {
    Ok(rig
        .harness
        .compact(
            order()?,
            &rig.world.run_context(),
            &AgentLabel::new("main")?,
            &Doc { n: 0 },
            rig.scripted.clone() as Arc<dyn Client>,
            turn,
        )
        .await)
}

#[tokio::test]
async fn given_a_thread_with_a_reply_when_a_compaction_is_ordered_then_the_entry_opens_the_turn_the_turn_is_closed_completed_and_the_report_is_stored()
-> Res {
    let rig = rig_with_a_reply(vec![text(SUMMARY, 0)]).await?;
    let turn = TurnId::from_uuid(uuid())?;

    let report = compact(&rig, turn).await?;

    let conversation = rig.history.read(&rig.world.thread).await?;
    let ai = conversation
        .turn(&turn)?
        .as_ai()
        .ok_or("the order turn is not an AI turn")?
        .clone();
    let TurnEntry::Compaction(entry) = &ai.entries()[0] else {
        return Err("the first entry of the turn is not the compaction".into());
    };
    assert_eq!(entry.summary(), SUMMARY);
    assert!(ai.is_closed());
    assert!(
        matches!(
            &report,
            CompactionReport::Stored(stored)
                if stored.entry == entry.id()
                    && stored.before.is_none()
                    && stored.kind == SummaryKind::Text
        ),
        "{report:?}"
    );
    let request = &rig.scripted.requests()[1];
    assert_eq!(
        request.system().map(|system| system.as_str()),
        Some("the prompt of the runner")
    );
    assert_eq!(
        request
            .last_user_text()
            .map(|text| text.as_str().to_owned()),
        Some(format!(
            "{BASE}\n\n## Additional instructions\n\nKeep every figure."
        ))
    );
    let names: Vec<&str> = request
        .tools()
        .iter()
        .map(|tool| tool.name().as_str())
        .collect();
    assert!(names.contains(&br_agentic_harness::SEND_MAIL), "{names:?}");
    Ok(())
}

#[tokio::test]
async fn given_an_empty_thread_when_a_compaction_is_ordered_then_no_call_is_made_and_the_report_is_nothing_to_summarize()
-> Res {
    let world = World::new()?;
    let harness = world.builder().build();
    let scripted = Scripted::new(false, vec![text(SUMMARY, 0)])?;

    let report = harness
        .compact(
            order()?,
            &world.run_context(),
            &AgentLabel::new("main")?,
            &Doc { n: 0 },
            scripted.clone() as Arc<dyn Client>,
            TurnId::from_uuid(uuid())?,
        )
        .await;

    assert!(
        matches!(
            report,
            CompactionReport::NotMade {
                reason: NotMadeReason::NothingToSummarize
            }
        ),
        "{report:?}"
    );
    assert!(scripted.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn given_an_order_whose_answer_is_a_tool_call_when_it_runs_then_nothing_is_written() -> Res {
    let rig = rig_with_a_reply(vec![Answer::ToolCall]).await?;
    let turn = TurnId::from_uuid(uuid())?;

    let report = compact(&rig, turn).await?;

    assert!(
        matches!(
            report,
            CompactionReport::NotMade {
                reason: NotMadeReason::ToolCall
            }
        ),
        "{report:?}"
    );
    let conversation = rig.history.read(&rig.world.thread).await?;
    assert!(conversation.turn(&turn).is_err());
    Ok(())
}

#[tokio::test]
async fn given_an_order_whose_answer_refuses_and_holds_a_tool_call_when_it_runs_then_the_report_is_not_made_refused_and_nothing_is_written()
-> Res {
    for answer in [
        Answer::RefusalWithToolCall,
        Answer::ServedRefusalWithToolCall,
    ] {
        let rig = rig_with_a_reply(vec![answer]).await?;
        let turn = TurnId::from_uuid(uuid())?;

        let report = compact(&rig, turn).await?;

        assert!(
            matches!(
                report,
                CompactionReport::NotMade {
                    reason: NotMadeReason::Refused
                }
            ),
            "{report:?}"
        );
        let conversation = rig.history.read(&rig.world.thread).await?;
        assert!(conversation.turn(&turn).is_err());
    }
    Ok(())
}

#[tokio::test]
async fn given_an_order_whose_call_fails_when_it_runs_then_the_report_is_failed() -> Res {
    let rig = rig_with_a_reply(vec![Answer::Fails]).await?;

    let report = compact(&rig, TurnId::from_uuid(uuid())?).await?;

    assert!(
        matches!(report, CompactionReport::Failed { .. }),
        "{report:?}"
    );
    Ok(())
}

fn nothing_to_summarize(report: &CompactionReport) -> bool {
    matches!(
        report,
        CompactionReport::NotMade {
            reason: NotMadeReason::NothingToSummarize
        }
    )
}

/// A message that holds only a failed closure, as a failed order leaves it.
async fn failed_order_message(rig: &Rig) -> Res {
    let turn = br_agentic_contract::AiTurnRef {
        id: TurnId::from_uuid(uuid())?,
        agent: rig.world.agent,
        author: rig.world.author.clone(),
    };
    let closure = br_llm_messages::TurnClosure::new(
        entry_id()?,
        br_llm_messages::ClosureReason::failed("the summary call failed")?,
    );
    rig.history
        .add_entry(&rig.world.thread, turn, TurnEntry::TurnClosure(closure))
        .await?;
    Ok(())
}

#[tokio::test]
async fn given_a_stored_order_when_a_second_order_comes_with_nothing_new_then_no_call_is_made_and_the_report_is_nothing_to_summarize()
-> Res {
    let rig = rig_with_a_reply(vec![text(SUMMARY, 0), text(SUMMARY, 0)]).await?;
    let first = compact(&rig, TurnId::from_uuid(uuid())?).await?;
    assert!(matches!(first, CompactionReport::Stored(_)), "{first:?}");
    let second_turn = TurnId::from_uuid(uuid())?;

    let second = compact(&rig, second_turn).await?;

    assert!(nothing_to_summarize(&second), "{second:?}");
    assert_eq!(rig.scripted.requests().len(), 2, "no second summary call");
    let conversation = rig.history.read(&rig.world.thread).await?;
    assert!(conversation.turn(&second_turn).is_err());
    Ok(())
}

#[tokio::test]
async fn given_a_stored_order_then_a_message_with_only_a_failed_closure_when_an_order_comes_then_the_report_is_nothing_to_summarize()
-> Res {
    let rig = rig_with_a_reply(vec![text(SUMMARY, 0), text(SUMMARY, 0)]).await?;
    let first = compact(&rig, TurnId::from_uuid(uuid())?).await?;
    assert!(matches!(first, CompactionReport::Stored(_)), "{first:?}");
    failed_order_message(&rig).await?;

    let report = compact(&rig, TurnId::from_uuid(uuid())?).await?;

    assert!(nothing_to_summarize(&report), "{report:?}");
    assert_eq!(rig.scripted.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn given_a_stored_order_then_a_new_human_message_when_an_order_comes_then_it_is_stored_and_covers_the_message()
-> Res {
    let rig = rig_with_a_reply(vec![text(SUMMARY, 0), text(SUMMARY, 0)]).await?;
    let first = compact(&rig, TurnId::from_uuid(uuid())?).await?;
    assert!(matches!(first, CompactionReport::Stored(_)), "{first:?}");
    let message = rig.human("One more figure, please.").await?;

    let report = compact(&rig, TurnId::from_uuid(uuid())?).await?;

    let CompactionReport::Stored(stored) = &report else {
        return Err(format!("{report:?}").into());
    };
    assert_eq!(stored.covers_up_to, message);
    assert_eq!(rig.scripted.requests().len(), 3);
    Ok(())
}

#[tokio::test]
async fn given_a_native_order_when_it_is_stored_then_the_report_carries_the_usage_of_the_call_report()
-> Res {
    let rig = Rig::open(
        true,
        vec![
            text("the report", 500),
            Answer::Native {
                summary: SUMMARY.to_owned(),
                replay: true,
            },
        ],
        None,
    )
    .await?;
    rig.step().await?;

    let report = compact(&rig, TurnId::from_uuid(uuid())?).await?;

    let CompactionReport::Stored(stored) = &report else {
        return Err(format!("{report:?}").into());
    };
    assert_eq!(stored.kind, SummaryKind::Native);
    assert_eq!(
        stored.usage,
        Some(br_llm_messages::Usage::of_input_tokens(40).with_output_tokens(10))
    );
    Ok(())
}
