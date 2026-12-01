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
