use br_agentic_contract::PortError;
use br_llm_messages::{EntryId, Usage};

use crate::compaction::tokens::ContextTokens;

/// The kind of a summary: made by the provider itself on a request that asks for one
/// (`Native`), or the text of the answer of a normal model call (`Text`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SummaryKind {
    Native,
    Text,
}

/// Why no compaction entry was made, when nothing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NotMadeReason {
    /// The model answered with a tool call.
    ToolCall,
    /// The model refused to answer.
    Refused,
    /// The answer was cut by the output limit.
    OutputExhausted,
    /// The answer holds no summary.
    NoSummary,
    /// The thread holds nothing to summarize for the agent.
    NothingToSummarize,
}

/// A compaction whose entry the thread holds.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StoredCompaction {
    /// The compaction entry.
    pub entry: EntryId,
    /// The last entry that the summary covers.
    pub covers_up_to: EntryId,
    /// The context tokens that the harness measured before the compaction; absent for an order.
    pub before: Option<ContextTokens>,
    pub kind: SummaryKind,
    /// The usage of the summary call; absent when the model client gave none.
    pub usage: Option<Usage>,
}

impl StoredCompaction {
    pub fn new(
        entry: EntryId,
        covers_up_to: EntryId,
        before: Option<ContextTokens>,
        kind: SummaryKind,
        usage: Option<Usage>,
    ) -> Self {
        Self {
            entry,
            covers_up_to,
            before,
            kind,
            usage,
        }
    }
}

/// The result of one compaction that the harness tried. A plain value: it holds no text of the
/// thread and no text of the summary.
#[derive(Debug)]
pub enum CompactionReport {
    Stored(StoredCompaction),
    NotMade {
        reason: NotMadeReason,
    },
    /// The summary call failed, or the compaction entry could not be stored.
    Failed {
        error: PortError,
    },
}
