use std::sync::Arc;

use br_llm_clients_core::{
    BoxFuture, CallOutcome, Capabilities, Client, ClientRequest, ClientSettings, StreamSink,
};

use crate::compaction::Kept;
use crate::shared::Shared;

/// Wraps the model client of a node. It passes each call unchanged, with the sink of the caller,
/// gives the outcome back unchanged, and keeps for each agent of a run the last request, the
/// client that received it and the usage of its answer. It never rewrites, delays, repeats or
/// refuses a call.
pub struct ClientAdapter {
    inner: Arc<dyn Client>,
    shared: Arc<Shared>,
}

impl ClientAdapter {
    pub(crate) fn new(inner: Arc<dyn Client>, shared: Arc<Shared>) -> Self {
        Self { inner, shared }
    }
}

impl Client for ClientAdapter {
    fn call<'a>(
        &'a self,
        request: &'a ClientRequest,
        sink: &'a mut dyn StreamSink,
    ) -> BoxFuture<'a, CallOutcome> {
        Box::pin(async move {
            let related =
                self.shared
                    .kept
                    .relate(request.reply_entry())
                    .and_then(|(thread, agent)| {
                        let instance = self.shared.compactions.instance_of(thread)?;
                        Some((thread, agent, instance))
                    });
            let outcome = self.inner.call(request, sink).await;
            if let Some((thread, agent, instance)) = related {
                self.shared.kept.keep(
                    thread,
                    agent,
                    Kept {
                        instance,
                        request: Arc::new(request.clone()),
                        client: Arc::clone(&self.inner),
                        usage: outcome
                            .result()
                            .ok()
                            .and_then(|_| outcome.report().usage().cloned()),
                        since: Vec::new(),
                    },
                );
            }
            outcome
        })
    }

    fn settings(&self) -> &ClientSettings {
        self.inner.settings()
    }

    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
}
