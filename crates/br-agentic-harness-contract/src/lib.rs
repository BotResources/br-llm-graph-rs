#![doc = include_str!("../README.md")]

mod compaction;
mod fault;
mod history;
mod lifecycle;
mod mail;
pub mod memory;
mod open;
mod order_call;
mod path;
mod sandbox;
mod save;
mod seed;
mod skills;
mod start;
mod turn;

pub use br_agentic_contract::{
    AgentLabel, Cursor, Fields, IncomingBatch, IncomingContext, IncomingItem, InstanceId,
    MailDocument, MailId, NewMail, PortError, PortFuture, PromptPort, RunContext, Site,
    ThreadAccess, ThreadRef, ToolsPort, WebAccess,
};
pub use br_llm_messages::{AgentId, EntryId, TurnId, Usage};
pub use compaction::{
    Closed, CompactOrder, CompactionPolicy, CompactionReport, ContextTokens, EmptyInstruction,
    Instructions, Keep, NotMadeReason, StoredCompaction, SummaryKind,
};
pub use fault::OpenFault;
pub use history::{HarnessHistory, StoredAnswer};
pub use lifecycle::{RunEnd, RunLifecycle};
pub use mail::MailPort;
pub use open::{OpenRequest, Opened};
pub use order_call::CompactionOrderCall;
pub use path::{FilePath, InvalidFilePath};
pub use sandbox::{
    BoxId, Command, CommandResult, InvalidCommand, ProcessId, RunMode, RunOutcome, SandboxPort,
};
pub use save::{AlreadySaved, SaveReceipt};
pub use seed::{ContentHash, InvalidSeed, Seed, SeedEntry, SeedKind};
pub use skills::{InvalidSkillName, SkillName, SkillSummary, SkillsPort};
pub use start::{FreshReason, StartKind};
pub use turn::TurnRef;
