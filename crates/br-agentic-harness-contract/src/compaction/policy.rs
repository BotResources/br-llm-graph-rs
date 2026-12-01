use crate::compaction::instructions::Instructions;
use crate::compaction::keep::Keep;
use crate::compaction::tokens::ContextTokens;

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
