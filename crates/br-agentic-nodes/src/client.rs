use std::sync::Arc;

use br_llm_clients_core::Client;

/// What the runner declares about the native reasoning of a model client.
/// The node never reads the settings of a client: this declaration is the
/// only source. It drives the shape of the critic answer only: no response is
/// ever checked for a thinking block, so a response without one is never a
/// failure, whatever the declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingExpectation {
    /// The model reasons natively when it needs to (a provider may return no
    /// thinking block even then). The critic answer is `is_validated` and
    /// `message`, with no `thinking` field.
    Expected,
    /// The model does not reason natively. The critic answer has a required
    /// `thinking` field first, its chain of thought, then `is_validated` and
    /// `message`.
    NotExpected,
}

#[derive(Clone)]
pub struct ModelClient {
    client: Arc<dyn Client>,
    expectation: ThinkingExpectation,
}

impl ModelClient {
    pub fn new(client: Arc<dyn Client>, expectation: ThinkingExpectation) -> Self {
        Self {
            client,
            expectation,
        }
    }

    pub fn client(&self) -> &dyn Client {
        &*self.client
    }

    /// True for `Expected`: the model reasons natively, so the critic answer
    /// asks for no `thinking` field of its own.
    pub fn thinks_natively(&self) -> bool {
        self.expectation == ThinkingExpectation::Expected
    }
}

impl std::fmt::Debug for ModelClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelClient")
            .field("expectation", &self.expectation)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct FallbackList {
    clients: Vec<ModelClient>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a fallback list or a ladder holds at least one entry")]
pub struct EmptyList;

impl FallbackList {
    pub fn new(clients: Vec<ModelClient>) -> Result<Self, EmptyList> {
        if clients.is_empty() {
            return Err(EmptyList);
        }
        Ok(Self { clients })
    }

    pub fn len(&self) -> usize {
        self.clients.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&ModelClient> {
        self.clients.get(index)
    }
}

impl From<ModelClient> for FallbackList {
    fn from(client: ModelClient) -> Self {
        Self {
            clients: vec![client],
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ladder {
    entries: Vec<FallbackList>,
}

impl Ladder {
    pub fn new(entries: Vec<FallbackList>) -> Result<Self, EmptyList> {
        if entries.is_empty() {
            return Err(EmptyList);
        }
        Ok(Self { entries })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry(&self, position: u32) -> &FallbackList {
        let last = self.entries.len().saturating_sub(1);
        let index = usize::try_from(position).map_or(last, |index| index.min(last));
        &self.entries[index]
    }
}
