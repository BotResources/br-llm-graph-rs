use br_agentic_contract::PortError;
use br_llm_messages::{EntryId, Usage};

/// A count of context tokens: the size, in tokens, of what one model call is sent and what it
/// answers. An absolute count: it is not a share of the context window of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextTokens(u64);

impl ContextTokens {
    pub const fn new(tokens: u64) -> Self {
        Self(tokens)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

impl From<u64> for ContextTokens {
    fn from(tokens: u64) -> Self {
        Self(tokens)
    }
}

/// How much of the end of the thread stays as it is, outside the summary.
/// In this minor a harness serves `Messages(0)` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Keep {
    /// The last `n` messages stay as they are. Zero: the summary covers everything that the
    /// agent would be sent.
    Messages(u32),
}

impl Default for Keep {
    fn default() -> Self {
        Self::NONE
    }
}

impl Keep {
    /// The default keep: zero messages.
    pub const NONE: Keep = Keep::Messages(0);

    /// Whether the keep is zero messages, the only keep a harness of this minor serves.
    pub fn is_zero(self) -> bool {
        matches!(self, Keep::Messages(0))
    }
}

/// A base instruction that is empty or blank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the base instruction of a compaction is empty")]
pub struct EmptyInstruction;

/// The base instruction, given by the runner and never empty, and the custom instruction of
/// the one who orders the Job, which the harness adds after the base under a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instructions {
    base: String,
    custom: Option<String>,
}

impl Instructions {
    pub fn new(base: impl Into<String>) -> Result<Self, EmptyInstruction> {
        let base = base.into();
        if base.trim().is_empty() {
            return Err(EmptyInstruction);
        }
        Ok(Self { base, custom: None })
    }

    /// Sets the custom instruction. A blank text is no custom instruction.
    pub fn with_custom(mut self, custom: impl Into<String>) -> Self {
        let custom = custom.into();
        self.custom = (!custom.trim().is_empty()).then_some(custom);
        self
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn custom(&self) -> Option<&str> {
        self.custom.as_deref()
    }
}

/// What the harness may do by itself during the run of a reply Job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionPolicy {
    threshold: Option<ContextTokens>,
    keep: Keep,
    instructions: Instructions,
}

impl CompactionPolicy {
    /// A policy with no automatic threshold and the default keep (zero messages).
    pub fn new(instructions: Instructions) -> Self {
        Self {
            threshold: None,
            keep: Keep::default(),
            instructions,
        }
    }

    pub fn with_threshold(mut self, threshold: ContextTokens) -> Self {
        self.threshold = Some(threshold);
        self
    }

    pub fn with_keep(mut self, keep: Keep) -> Self {
        self.keep = keep;
        self
    }

    /// With no threshold, the harness never compacts by itself in the run.
    pub fn threshold(&self) -> Option<ContextTokens> {
        self.threshold
    }

    pub fn keep(&self) -> Keep {
        self.keep
    }

    pub fn instructions(&self) -> &Instructions {
        &self.instructions
    }
}

/// A Job that only compacts. No threshold and no keep: the summary covers everything that the
/// agent would be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactOrder {
    instructions: Instructions,
}

impl CompactOrder {
    pub fn new(instructions: Instructions) -> Self {
        Self { instructions }
    }

    pub fn instructions(&self) -> &Instructions {
        &self.instructions
    }
}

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

/// What close gives: the compaction reports of the run, in the order in which they were made,
/// and the first failure of an act of close, if any. The reports are given whatever the end.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Closed {
    pub reports: Vec<CompactionReport>,
    pub failure: Option<PortError>,
}

impl Closed {
    pub fn new(reports: Vec<CompactionReport>, failure: Option<PortError>) -> Self {
        Self { reports, failure }
    }

    /// The first failure of close as an error, the reports as the success.
    pub fn into_result(self) -> Result<Vec<CompactionReport>, PortError> {
        match self.failure {
            Some(failure) => Err(failure),
            None => Ok(self.reports),
        }
    }
}
