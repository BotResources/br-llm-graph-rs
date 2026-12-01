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
