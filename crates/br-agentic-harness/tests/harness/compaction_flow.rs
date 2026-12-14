use br_agentic_harness::{
    CompactionOrderCall, CompactionReport, Instructions, NotMadeReason, SummaryKind,
};
use std::sync::Arc;

use crate::common::*;
use crate::compaction_rig::*;

#[tokio::test]
async fn given_a_context_under_the_threshold_when_the_node_reads_then_no_summary_call_is_made_and_no_report()
-> Res {
    let rig = Rig::open(false, vec![text("half done", 20)], Some(policy(10_000)?)).await?;
    rig.step().await?;

    let read = rig.read().await?;

    assert!(read.iter().all(|item| compaction_of(item).is_none()));
    assert_eq!(rig.scripted.requests().len(), 1);
    assert!(rig.close().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn given_a_context_over_the_threshold_and_a_client_with_no_compaction_when_the_node_reads_then_a_text_summary_is_handed_first_and_reported_stored()
-> Res {
    let rig = Rig::open(
        false,
        vec![text("half done", 500), text(SUMMARY, 0)],
        Some(policy(100)?),
    )
    .await?;
    let response = rig.step().await?;

    let read = rig.read().await?;

    let entry = read
        .first()
        .and_then(compaction_of)
        .ok_or("the read gives no compaction entry first")?
        .clone();
    assert_eq!(entry.summary(), SUMMARY);
    assert_eq!(entry.covers_up_to(), response.id());
    assert_eq!(entry.agent(), rig.world.agent);
    assert!(entry.replay().is_none());
    assert!(entry.producer().is_none());
    let requests = rig.scripted.requests();
    let (step, summary) = (&requests[0], &requests[1]);
    assert_eq!(
        summary.last_user_text().map(|text| text.as_str()),
        Some(BASE)
    );
    assert!(summary.tool_calls_forbidden());
    assert!(summary.compaction_instructions().is_none());
    assert_eq!(summary.system(), step.system());
    assert_eq!(summary.tools(), step.tools());
    assert_eq!(
        summary.history().turns()[..step.history().turns().len() - 1],
        step.history().turns()[..step.history().turns().len() - 1],
        "the summary request starts as the kept request starts"
    );
    rig.store_and_mark(&read[0]).await?;
    let reports = rig.close().await?;
    assert!(
        matches!(
            reports.as_slice(),
            [CompactionReport::Stored(stored)]
                if stored.entry == entry.id()
                    && stored.covers_up_to == response.id()
                    && stored.kind == SummaryKind::Text
                    && stored.before.is_some_and(|before| before.get() > 100)
                    && stored.usage.is_some()
        ),
        "{reports:?}"
    );
    Ok(())
}

#[tokio::test]
async fn given_a_native_summary_whose_call_report_names_no_provider_when_it_is_made_then_the_entry_holds_no_producer()
-> Res {
    let scripted = Scripted::unnamed(
        true,
        vec![
            text("half done", 500),
            Answer::Native {
                summary: SUMMARY.to_owned(),
                replay: false,
            },
        ],
    )?;
    let rig = Rig::open_with(scripted, Some(policy(100)?)).await?;
    rig.step().await?;

    let read = rig.read().await?;

    let entry = read
        .first()
        .and_then(compaction_of)
        .ok_or("no compaction entry")?;
    assert_eq!(entry.summary(), SUMMARY);
    assert!(entry.producer().is_none());
    Ok(())
}

#[tokio::test]
async fn given_a_client_that_declares_compaction_when_the_threshold_is_crossed_then_the_summary_is_native_with_its_replay_material_and_producer()
-> Res {
    let rig = Rig::open(
        true,
        vec![
            text("half done", 500),
            Answer::Native {
                summary: SUMMARY.to_owned(),
                replay: true,
            },
        ],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;

    let read = rig.read().await?;

    let entry = read
        .first()
        .and_then(compaction_of)
        .ok_or("no compaction entry")?
        .clone();
    let summary = &rig.scripted.requests()[1];
    assert_eq!(
        summary.compaction_instructions().map(|text| text.as_str()),
        Some(BASE)
    );
    assert!(summary.last_user_text().is_none());
    assert_eq!(entry.summary(), SUMMARY);
    assert!(entry.replay().is_some());
    let producer = entry.producer().ok_or("no producer")?;
    assert_eq!(
        (producer.platform(), producer.model()),
        ("scripted", "scripted-model")
    );
    rig.store_and_mark(&read[0]).await?;
    let reports = rig.close().await?;
    assert!(
        matches!(reports.as_slice(), [CompactionReport::Stored(stored)] if stored.kind == SummaryKind::Native),
        "{reports:?}"
    );
    Ok(())
}

async fn not_made_by(
    compaction: bool,
    answer: Answer,
) -> Result<NotMadeReason, Box<dyn std::error::Error>> {
    let rig = Rig::open(
        compaction,
        vec![text("half done", 500), answer, text("more", 900)],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    let first = rig.read().await?;
    rig.step().await?;
    let second = rig.read().await?;

    assert!(
        first
            .iter()
            .chain(&second)
            .all(|item| compaction_of(item).is_none())
    );
    assert_eq!(
        rig.scripted.requests().len(),
        3,
        "no second summary call in the run"
    );
    let reports = rig.close().await?;
    match reports.as_slice() {
        [CompactionReport::NotMade { reason }] => Ok(*reason),
        other => Err(format!("{other:?}").into()),
    }
}

#[tokio::test]
async fn given_a_summary_answer_that_is_a_tool_call_when_the_threshold_is_crossed_then_nothing_is_written_and_the_report_is_not_made_tool_call()
-> Res {
    assert_eq!(
        not_made_by(false, Answer::ToolCall).await?,
        NotMadeReason::ToolCall
    );
    Ok(())
}

#[tokio::test]
async fn given_a_summary_answer_cut_by_the_output_limit_when_it_holds_text_then_the_report_is_not_made_output_exhausted()
-> Res {
    assert_eq!(
        not_made_by(false, Answer::CutText).await?,
        NotMadeReason::OutputExhausted
    );
    Ok(())
}

#[tokio::test]
async fn given_a_refused_summary_call_with_or_without_text_when_the_threshold_is_crossed_then_the_report_is_not_made_refused()
-> Res {
    for answer in [Answer::Refusal, Answer::RefusalWithText] {
        assert_eq!(not_made_by(false, answer).await?, NotMadeReason::Refused);
    }
    Ok(())
}

#[tokio::test]
async fn given_a_refused_summary_call_that_holds_a_tool_call_when_the_threshold_is_crossed_then_the_report_is_not_made_refused_not_tool_call()
-> Res {
    for answer in [
        Answer::RefusalWithToolCall,
        Answer::ServedRefusalWithToolCall,
    ] {
        assert_eq!(not_made_by(false, answer).await?, NotMadeReason::Refused);
    }
    Ok(())
}

#[tokio::test]
async fn given_an_answer_with_no_summary_when_text_or_native_then_the_report_is_not_made_no_summary()
-> Res {
    assert_eq!(
        not_made_by(false, Answer::Empty).await?,
        NotMadeReason::NoSummary
    );
    assert_eq!(
        not_made_by(true, text(SUMMARY, 0)).await?,
        NotMadeReason::NoSummary
    );
    Ok(())
}

#[tokio::test]
async fn given_a_summary_call_that_fails_when_the_threshold_is_crossed_then_the_read_still_answers_and_the_report_is_failed()
-> Res {
    let rig = Rig::open(
        false,
        vec![text("half done", 500), Answer::Fails],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;

    let read = rig.read().await;

    assert!(read.is_ok());
    let reports = rig.close().await?;
    assert!(
        matches!(reports.as_slice(), [CompactionReport::Failed { .. }]),
        "{reports:?}"
    );
    Ok(())
}

#[tokio::test]
async fn given_a_compaction_entry_not_marked_yet_when_the_node_reads_again_then_the_same_entry_comes_first_and_no_call_is_made()
-> Res {
    let rig = Rig::open(
        false,
        vec![text("half done", 500), text(SUMMARY, 0)],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    let first = rig.read().await?;

    let second = rig.read().await?;

    assert_eq!(
        first
            .first()
            .and_then(compaction_of)
            .map(|entry| entry.id()),
        second
            .first()
            .and_then(compaction_of)
            .map(|entry| entry.id())
    );
    assert_eq!(rig.scripted.requests().len(), 2);
    let reports = rig.close().await?;
    assert!(
        matches!(reports.as_slice(), [CompactionReport::Failed { .. }]),
        "an entry never written is Failed at close: {reports:?}"
    );
    Ok(())
}

#[tokio::test]
async fn given_a_mail_in_the_same_read_when_the_threshold_is_crossed_then_the_mail_follows_the_compaction_entry()
-> Res {
    let rig = Rig::open(
        false,
        vec![text("half done", 500), text(SUMMARY, 0)],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    rig.world
        .deliver(new_mail(&[rig.world.agent], "new work")?)?;

    let read = rig.read().await?;

    assert_eq!(read.len(), 2);
    assert!(compaction_of(&read[0]).is_some());
    assert!(matches!(
        read[1],
        br_agentic_contract::IncomingItem::Mail(_)
    ));
    Ok(())
}

#[tokio::test]
async fn given_a_stored_compaction_when_the_node_reads_before_a_new_call_then_nothing_is_measured_and_a_later_call_compacts_again()
-> Res {
    let rig = Rig::open(
        false,
        vec![
            text("half done", 500),
            text(SUMMARY, 0),
            text("more done", 600),
            text("second summary", 0),
        ],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    let read = rig.read().await?;
    rig.store_and_mark(&read[0]).await?;

    let after_mark = rig.read().await?;
    rig.step().await?;
    let later = rig.read().await?;

    assert!(after_mark.iter().all(|item| compaction_of(item).is_none()));
    let second = later
        .first()
        .and_then(compaction_of)
        .ok_or("no second compaction")?;
    assert_eq!(second.summary(), "second summary");
    rig.store_and_mark(&later[0]).await?;
    let reports = rig.close().await?;
    assert!(
        matches!(
            reports.as_slice(),
            [CompactionReport::Stored(_), CompactionReport::Stored(_)]
        ),
        "{reports:?}"
    );
    Ok(())
}

#[tokio::test]
async fn given_a_run_at_its_first_read_when_no_model_call_was_made_then_nothing_is_measured() -> Res
{
    let rig = Rig::open(false, vec![text(SUMMARY, 0)], Some(policy(0)?)).await?;

    let read = rig.read().await?;

    assert!(read.is_empty());
    assert!(rig.scripted.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn given_a_run_with_no_policy_when_the_context_is_large_then_it_behaves_as_0_2_no_call_and_no_entry_is_added()
-> Res {
    let rig = Rig::open(false, vec![text("half done", 1_000_000)], None).await?;
    rig.step().await?;

    let read = rig.read().await?;

    assert!(read.is_empty());
    assert_eq!(rig.scripted.requests().len(), 1);
    assert!(rig.close().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn given_a_policy_with_a_custom_instruction_when_the_summary_is_asked_then_the_custom_follows_the_base_under_a_heading()
-> Res {
    let policy = br_agentic_harness::CompactionPolicy::new(
        Instructions::new(BASE)?.with_custom("Keep every figure."),
    )
    .with_threshold(br_agentic_harness::ContextTokens::new(100));
    let rig = Rig::open(
        false,
        vec![text("half done", 500), text(SUMMARY, 0)],
        Some(policy),
    )
    .await?;
    rig.step().await?;

    rig.read().await?;

    let instruction = rig.scripted.requests()[1]
        .last_user_text()
        .map(|text| text.as_str().to_owned())
        .ok_or("no instruction")?;
    assert_eq!(
        instruction,
        format!("{BASE}\n\n## Additional instructions\n\nKeep every figure.")
    );
    Ok(())
}

#[tokio::test]
async fn given_a_call_that_fails_because_the_context_is_too_large_when_the_node_reads_then_no_compaction_starts()
-> Res {
    let rig = Rig::open(
        false,
        vec![Answer::TooLong, text(SUMMARY, 0)],
        Some(policy(0)?),
    )
    .await?;
    assert!(rig.step().await.is_err());

    let read = rig.read().await?;

    assert!(read.is_empty());
    assert_eq!(rig.scripted.requests().len(), 1);
    Ok(())
}

#[tokio::test]
async fn given_a_client_that_is_not_wrapped_when_the_threshold_is_crossed_then_no_compaction_and_nothing_fails()
-> Res {
    let rig = Rig::open(false, vec![text("half done", 500)], Some(policy(100)?)).await?;
    let unwrapped = Rig {
        client: rig.scripted.clone() as std::sync::Arc<dyn br_llm_clients_core::Client>,
        ..rig
    };
    unwrapped.step().await?;

    let read = unwrapped.read().await?;

    assert!(read.is_empty());
    assert!(unwrapped.close().await?.is_empty());
    Ok(())
}

/// 25 characters: about 6 tokens by the estimate.
const SHORT: &str = "The report is ready, sir.";

#[tokio::test]
async fn given_a_final_answer_of_25_characters_when_the_context_is_measured_then_it_adds_6_tokens_to_the_usage()
-> Res {
    assert_eq!(SHORT.chars().count(), 25);
    let rig = Rig::open(
        false,
        vec![text(SHORT, 1000), text(SUMMARY, 5)],
        Some(policy(1000)?),
    )
    .await?;
    rig.step().await?;

    let read = rig.read().await?;

    rig.store_and_mark(read.first().ok_or("no compaction entry")?)
        .await?;
    let reports = rig.close().await?;
    let [CompactionReport::Stored(stored)] = reports.as_slice() else {
        return Err(format!("{reports:?}").into());
    };
    assert_eq!(stored.before.map(|tokens| tokens.get()), Some(1006));
    Ok(())
}

#[tokio::test]
async fn given_a_stored_compaction_when_only_a_short_answer_is_added_under_the_threshold_then_no_second_summary_is_asked()
-> Res {
    let rig = Rig::open(
        false,
        vec![text("half done", 500), text(SUMMARY, 5), text(SHORT, 90)],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    let read = rig.read().await?;
    rig.store_and_mark(read.first().ok_or("no compaction entry")?)
        .await?;
    rig.step().await?;

    let again = rig.read().await?;

    assert!(again.iter().all(|item| compaction_of(item).is_none()));
    assert_eq!(rig.scripted.requests().len(), 3);
    let reports = rig.close().await?;
    assert!(
        matches!(reports.as_slice(), [CompactionReport::Stored(_)]),
        "{reports:?}"
    );
    Ok(())
}

/// The usage of a step of the live proof: the input count holds the cache write.
fn live_usage(input: u64, cache_write: u64, output: u64) -> br_llm_messages::Usage {
    br_llm_messages::Usage::of_input_tokens(input)
        .with_cache_creation_input_tokens(cache_write)
        .with_output_tokens(output)
}

#[tokio::test]
async fn given_a_step_whose_input_holds_a_cache_write_when_the_context_is_measured_then_the_cache_is_counted_once_and_the_output_not_on_top_of_its_text()
-> Res {
    let rig = Rig::open(
        false,
        vec![
            Answer::TextWith {
                text: SHORT.to_owned(),
                usage: live_usage(5069, 5065, 356),
            },
            text(SUMMARY, 5),
        ],
        Some(policy(5000)?),
    )
    .await?;
    rig.step().await?;

    let read = rig.read().await?;

    rig.store_and_mark(read.first().ok_or("no compaction entry")?)
        .await?;
    let reports = rig.close().await?;
    let [CompactionReport::Stored(stored)] = reports.as_slice() else {
        return Err(format!("{reports:?}").into());
    };
    assert_eq!(stored.before.map(|tokens| tokens.get()), Some(5069 + 6));
    Ok(())
}

#[tokio::test]
async fn given_the_live_step_after_a_compaction_with_5197_input_tokens_and_a_short_answer_when_the_threshold_is_7000_then_no_second_summary_is_asked()
-> Res {
    let rig = Rig::open(
        false,
        vec![
            Answer::TextWith {
                text: "half done".to_owned(),
                usage: live_usage(8746, 8742, 300),
            },
            text(SUMMARY, 5),
            Answer::TextWith {
                text: SHORT.to_owned(),
                usage: live_usage(5197, 5193, 30),
            },
        ],
        Some(policy(7000)?),
    )
    .await?;
    rig.step().await?;
    let read = rig.read().await?;
    rig.store_and_mark(read.first().ok_or("no compaction entry")?)
        .await?;
    rig.step().await?;

    let again = rig.read().await?;

    assert!(again.iter().all(|item| compaction_of(item).is_none()));
    assert_eq!(rig.scripted.requests().len(), 3);
    let reports = rig.close().await?;
    assert!(
        matches!(reports.as_slice(), [CompactionReport::Stored(stored)] if stored.before.map(|tokens| tokens.get()) == Some(8746 + 2)),
        "{reports:?}"
    );
    Ok(())
}

#[tokio::test]
async fn given_only_closures_after_the_latest_compaction_when_the_threshold_is_crossed_at_a_read_then_no_call_is_made_the_report_is_nothing_to_summarize_and_the_run_stops_compacting()
-> Res {
    let rig = Rig::open(
        false,
        vec![
            text("the report", 500),
            text(SUMMARY, 0),
            text("dropped", 5000),
            text("written", 5000),
        ],
        Some(policy(100)?),
    )
    .await?;
    rig.step().await?;
    let order = rig
        .harness
        .compact(
            br_agentic_harness::CompactOrder::new(Instructions::new(BASE)?),
            &rig.world.run_context(),
            &br_agentic_contract::AgentLabel::new("main")?,
            &Doc { n: 0 },
            rig.scripted.clone() as Arc<dyn br_llm_clients_core::Client>,
            br_llm_messages::TurnId::from_uuid(uuid())?,
        )
        .await;
    assert!(matches!(order, CompactionReport::Stored(_)), "{order:?}");
    rig.step_unwritten().await?;

    let read = rig.read().await?;

    assert!(read.iter().all(|item| compaction_of(item).is_none()));
    assert_eq!(rig.scripted.requests().len(), 3, "no summary call");
    rig.step().await?;
    let again = rig.read().await?;
    assert!(again.iter().all(|item| compaction_of(item).is_none()));
    assert_eq!(
        rig.scripted.requests().len(),
        4,
        "no summary call after NotMade"
    );
    let reports = rig.close().await?;
    assert!(
        matches!(
            reports.as_slice(),
            [CompactionReport::NotMade {
                reason: NotMadeReason::NothingToSummarize
            }]
        ),
        "{reports:?}"
    );
    Ok(())
}
