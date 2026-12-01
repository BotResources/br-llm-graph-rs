use br_agentic_contract::IncomingItem;
use br_agentic_contract::MailItem;
use br_agentic_harness_contract::ContextTokens;
use br_llm_messages::{InputTurn, Usage};

use crate::compaction::kept::{Kept, Written};

/// The estimate of a text: its number of characters divided by four.
fn estimate(characters: usize) -> u64 {
    u64::try_from(characters / 4).unwrap_or(u64::MAX)
}

fn usage_total(usage: &Usage) -> u64 {
    [
        usage.input_tokens(),
        usage.cache_read_input_tokens(),
        usage.cache_creation_input_tokens(),
        usage.output_tokens(),
    ]
    .into_iter()
    .flatten()
    .fold(0, u64::saturating_add)
}

fn written_characters(written: &Written) -> usize {
    let json = match written {
        Written::Entry { entry, .. } => entry.to_json(),
        Written::Input(turn) => InputTurn::to_json(turn),
    };
    json.map_or(0, |json| json.chars().count())
}

fn item_characters(item: &IncomingItem) -> usize {
    match item {
        IncomingItem::Entry(entry) => entry
            .entry()
            .to_json()
            .map_or(0, |json| json.chars().count()),
        IncomingItem::Mail(MailItem::To {
            subject,
            body,
            attachment_names,
            ..
        }) => {
            subject.chars().count()
                + body.chars().count()
                + attachment_names
                    .iter()
                    .map(|name| name.chars().count())
                    .sum::<usize>()
        }
        IncomingItem::Mail(MailItem::Cc { subject, .. }) => subject.chars().count(),
    }
}

/// The context of the agent: the usage of its last model call (input, cache read, cache write
/// and output tokens), plus the estimate of what was written since and of the items of this read.
/// None when the last call gave no usage.
pub(crate) fn measure(kept: &Kept, read: &[IncomingItem]) -> Option<ContextTokens> {
    let usage = usage_total(kept.usage.as_ref()?);
    let added: usize = kept.since.iter().map(written_characters).sum::<usize>()
        + read.iter().map(item_characters).sum::<usize>();
    Some(ContextTokens::new(usage.saturating_add(estimate(added))))
}
