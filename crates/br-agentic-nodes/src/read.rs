use std::num::NonZeroUsize;

use crate::worker::Worker;

const BATCH: NonZeroUsize = match NonZeroUsize::new(64) {
    Some(batch) => batch,
    None => NonZeroUsize::MIN,
};

impl Worker<'_> {
    /// Reads the incoming port and awaits the read. An error of the read is not
    /// a fault: the read ends and the queue keeps the items it holds. The read is
    /// dropped with the rest of the run on a cancel or a failure.
    pub(crate) async fn read_incoming(&mut self) {
        if let Some(incoming) = self.incoming.clone() {
            let _ = self.queue.read(&*incoming, &self.context, BATCH).await;
        }
    }
}
