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
