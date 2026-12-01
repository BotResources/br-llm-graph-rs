use crate::compaction::{Compactions, KeptCalls};
use crate::mail_set::MailSet;
use crate::runs::Runs;

#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) mails: MailSet,
    pub(crate) runs: Runs,
    pub(crate) compactions: Compactions,
    pub(crate) kept: KeptCalls,
}
