use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, PoisonError};

use br_agentic_contract::{
    Cursor, EntryItem, IncomingBatch, IncomingContext, IncomingItem, IncomingPort, PortError,
    PortFuture,
};
use br_agentic_harness_contract::{HarnessHistory, MailPort, StoredAnswer};
use br_llm_messages::{EntryId, IncomingEntry};
use tokio::runtime::Handle;
use tokio::task::JoinSet;

use crate::compaction::compact_at_read;
use crate::shared::Shared;

pub struct IncomingAdapter {
    history: Arc<dyn HarnessHistory>,
    mail: Option<Arc<dyn MailPort>>,
    shared: Arc<Shared>,
    waiting: Mutex<JoinSet<()>>,
}

impl IncomingAdapter {
    pub(crate) fn new(
        history: Arc<dyn HarnessHistory>,
        mail: Option<Arc<dyn MailPort>>,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            history,
            mail,
            shared,
            waiting: Mutex::new(JoinSet::new()),
        }
    }

    async fn mail_items(
        &self,
        context: &IncomingContext,
        after: Option<&Cursor>,
        limit: NonZeroUsize,
    ) -> Result<IncomingBatch, PortError> {
        match &self.mail {
            Some(mail) => mail.items(context, after, limit).await,
            None => Ok(IncomingBatch {
                items: Vec::new(),
                next: None,
            }),
        }
    }

    /// The compaction entry that this read gives first: the one handed and not marked yet, or a
    /// new one when the context is above the threshold.
    async fn compaction(
        &self,
        context: &IncomingContext,
        read: &[IncomingItem],
    ) -> Option<IncomingItem> {
        let compactions = &self.shared.compactions;
        let entry = match compactions.pending(context.instance, context.agent) {
            Some(entry) => entry,
            None => compact_at_read(&self.shared, context, read).await?,
        };
        EntryItem::new(IncomingEntry::Compaction(entry))
            .ok()
            .map(IncomingItem::Entry)
    }
}

async fn mark_when_stored(
    history: Arc<dyn HarnessHistory>,
    mail: Arc<dyn MailPort>,
    context: IncomingContext,
    item: EntryId,
) {
    if let Ok(StoredAnswer::Stored) = history.stored(&context.thread, item).await {
        let _ = mail.mark_read(&context, item).await;
    }
}

impl IncomingPort for IncomingAdapter {
    /// A read starts with the batch that has no cursor. The compaction entry of the read is the
    /// first item of that batch; the items of the mail port follow it.
    fn items<'a>(
        &'a self,
        context: &'a IncomingContext,
        after: Option<&'a Cursor>,
        limit: NonZeroUsize,
    ) -> PortFuture<'a, Result<IncomingBatch, PortError>> {
        Box::pin(async move {
            let mut batch = self.mail_items(context, after, limit).await?;
            if after.is_none()
                && let Some(entry) = self.compaction(context, &batch.items).await
            {
                batch.items.insert(0, entry);
            }
            Ok(batch)
        })
    }

    fn mark_read<'a>(
        &'a self,
        context: &'a IncomingContext,
        item: EntryId,
    ) -> PortFuture<'a, Result<(), PortError>> {
        Box::pin(async move {
            if self.shared.compactions.marked(context.instance, item) {
                self.shared.kept.forget(context.thread, context.agent);
                return Ok(());
            }
            let Some(mail) = &self.mail else {
                return Ok(());
            };
            let handle = Handle::try_current().map_err(|_| {
                PortError::fault("the harness needs a Tokio runtime to wait for the stored signal")
            })?;
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            while waiting.try_join_next().is_some() {}
            waiting.spawn_on(
                mark_when_stored(Arc::clone(&self.history), Arc::clone(mail), *context, item),
                &handle,
            );
            Ok(())
        })
    }
}
