use br_agentic_contract::{IncomingItem, MailItem};
use br_agentic_harness_contract::ContextTokens;
use br_llm_clients_core::{
    ClientRequest, OutputMode, RenderedPart, RenderedResultPart, render_history,
};
use br_llm_messages::{
    ContentBlock, Conversation, EntryId, IncomingEntry, InputTurn, OpaqueJson, ProjectedThread,
    Turn, TurnId, Usage, Uuid,
};

use crate::compaction::history::next_history;
use crate::compaction::kept::Kept;

/// The estimate of a text: its number of characters divided by four.
fn estimate(characters: usize) -> u64 {
    u64::try_from(characters / 4).unwrap_or(u64::MAX)
}

/// The context size that the last call reports: its input tokens. In the client family the
/// input count already holds the cache read and cache write tokens (they are parts of it), so
/// they are not added again. The output of that call is not taken from the usage: its text is
/// in the history now and is counted with what was written since.
fn reported_context(usage: &Usage) -> Option<u64> {
    usage.input_tokens()
}

fn json_characters(json: &OpaqueJson) -> usize {
    json.to_json_string().map_or(0, |text| text.chars().count())
}

fn block_characters(block: &ContentBlock) -> usize {
    match block {
        ContentBlock::Text(text) => text.text().as_str().chars().count(),
        ContentBlock::Thinking(thinking) => thinking.text().chars().count(),
        ContentBlock::RuntimeToolCall(call) => {
            call.name().as_str().chars().count() + json_characters(call.arguments())
        }
        ContentBlock::ProviderToolCall(call) => call.arguments().map_or(0, json_characters),
        ContentBlock::Compaction(compaction) => compaction.summary().chars().count(),
        _ => 0,
    }
}

fn part_characters(part: &RenderedPart) -> usize {
    match part {
        RenderedPart::Text(text) => text.chars().count(),
        RenderedPart::ToolCall { call, .. } => {
            block_characters(&ContentBlock::RuntimeToolCall(call.clone()))
        }
        RenderedPart::ToolResult {
            tool_name, parts, ..
        } => {
            tool_name.as_str().chars().count()
                + parts
                    .iter()
                    .map(|part| match part {
                        RenderedResultPart::Text(text) => text.chars().count(),
                        _ => 0,
                    })
                    .sum::<usize>()
        }
        RenderedPart::Block(block) => block_characters(block),
        RenderedPart::Compaction(compaction) => compaction.summary().chars().count(),
        _ => 0,
    }
}

/// The characters of the text that a client sends for this request: the rendering of core,
/// so what a client leaves out (ids, keys, thinking of another agent) is not counted.
fn sent_characters(request: &ClientRequest) -> usize {
    render_history(request).map_or(0, |rendered| {
        rendered
            .messages()
            .iter()
            .flat_map(|message| message.parts())
            .map(part_characters)
            .sum()
    })
}

fn request_of(kept: &Kept, history: ProjectedThread) -> Option<ClientRequest> {
    ClientRequest::new(
        None,
        history,
        kept.request.reply_turn(),
        kept.request.reply_entry(),
        Vec::new(),
        OutputMode::Plain,
    )
    .ok()
}

/// What was written since the kept call: the text of the next request less the text of the
/// kept one.
fn written_characters(kept: &Kept) -> usize {
    let Some(next) = next_history(kept)
        .ok()
        .and_then(|history| request_of(kept, history))
    else {
        return 0;
    };
    let before = request_of(kept, kept.request.history().clone())
        .as_ref()
        .map_or(0, sent_characters);
    sent_characters(&next).saturating_sub(before)
}

/// The entry items of a read, rendered alone as one input turn of the thread of the agent.
fn read_entry_characters(kept: &Kept, entries: Vec<IncomingEntry>) -> usize {
    if entries.is_empty() {
        return 0;
    }
    let history = kept.request.history();
    let thread = (|| {
        let turn = InputTurn::new(TurnId::from_uuid(Uuid::now_v7()).ok()?, entries).ok()?;
        let mut conversation = Conversation::new(history.conversation());
        conversation.push_turn(Turn::InputTurn(turn)).ok()?;
        Some(conversation.project_for(history.agent()))
    })();
    let reply = EntryId::from_uuid(Uuid::now_v7()).ok();
    thread
        .zip(reply)
        .and_then(|(thread, reply)| {
            ClientRequest::new(
                None,
                thread,
                TurnId::from_uuid(Uuid::now_v7()).ok()?,
                reply,
                Vec::new(),
                OutputMode::Plain,
            )
            .ok()
        })
        .as_ref()
        .map_or(0, sent_characters)
}

fn mail_characters(mail: &MailItem) -> usize {
    match mail {
        MailItem::To {
            subject,
            body,
            attachment_names,
            ..
        } => {
            subject.chars().count()
                + body.chars().count()
                + attachment_names
                    .iter()
                    .map(|name| name.chars().count())
                    .sum::<usize>()
        }
        MailItem::Cc { subject, .. } => subject.chars().count(),
    }
}

fn read_characters(kept: &Kept, read: &[IncomingItem]) -> usize {
    let mut entries = Vec::new();
    let mut mails = 0;
    for item in read {
        match item {
            IncomingItem::Entry(entry) => entries.push(entry.entry().clone()),
            IncomingItem::Mail(mail) => mails += mail_characters(mail),
        }
    }
    mails + read_entry_characters(kept, entries)
}

/// The context of the agent: the input tokens of its last model call (cache read and cache
/// write included, once), plus the estimate of the text written since (its answer included)
/// and of the items of this read. The text is what a client sends: the text of the messages, the arguments of the tool
/// calls, the content of the tool results, the summaries, the thinking where it is sent.
/// None when the last call reported no input tokens.
pub(crate) fn measure(kept: &Kept, read: &[IncomingItem]) -> Option<ContextTokens> {
    let usage = reported_context(kept.usage.as_ref()?)?;
    let added = written_characters(kept) + read_characters(kept, read);
    Some(ContextTokens::new(usage.saturating_add(estimate(added))))
}
