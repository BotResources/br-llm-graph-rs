use crate::compaction::instructions::Instructions;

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
