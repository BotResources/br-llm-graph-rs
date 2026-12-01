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
async fn given_an_order_whose_call_fails_when_it_runs_then_the_report_is_failed() -> Res {
    let rig = rig_with_a_reply(vec![Answer::Fails]).await?;

    let report = compact(&rig, TurnId::from_uuid(uuid())?).await?;

    assert!(
        matches!(report, CompactionReport::Failed { .. }),
        "{report:?}"
    );
    Ok(())
}
