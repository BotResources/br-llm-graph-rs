# Changelog

All notable changes to `br-agentic-nodes` are documented here. The git tag
`br-agentic-nodes/v{version}` releases the crate. Format follows
[Keep a Changelog](https://keepachangelog.com/); versions follow semver.
Release headings have the form `## X.Y.Z - date` — the release pipeline greps
the `## X.Y.Z` prefix to decide whether a version ships.

## 0.6.1 - 2026-12-16

Patch of the line 0.6. It follows `br-llm-clients-core` 0.8. No code change.

### Changed

- Depends on `br-llm-clients-core` 0.8.0 and `br-agentic-contract` 0.5.1, each pinned by its git tag. An importer that names a type of these libraries moves its own pins to the same tags with this version: two versions of one library give two copies of its types.

## 0.6.0 - 2026-12-14

Breaking minor (a new line in major 0), to the intent of minor 0.6. It follows `br-agentic-contract` 0.5, `br-llm-messages` 2.2 and `br-llm-clients-core` 0.7.

### Breaking

- The thinking rule is removed: no response is checked for a thinking block, so a response without one is never a failure, in the critic, in the first step of a generator's pass, or in a ReAct step. `CallFailure::NoThinking`, `check_thinking` and `holds_thinking` are removed. Live probes showed that Claude with adaptive thinking, Azure Responses and Gemini often return no thinking block even with reasoning on, so the rule failed runs that had nothing wrong.
- `ModelClient::should_have_thought` is renamed `ModelClient::thinks_natively`.
- `ThinkingExpectation` keeps its two values, `Expected` and `NotExpected`, and now drives the shape of the critic answer only. `Expected`: the model reasons natively when it needs to; the answer is `{is_validated, message}`, with no `thinking` field. `NotExpected`: the model does not reason natively; the answer has a required `thinking` field first, where the node asks for the chain of thought of the model, then `is_validated` and `message`.
- Depends on `br-llm-clients-core` 0.7 (was 0.6): its `ClientError` variants carry the provider's detail.
- Depends on `br-agentic-contract` 0.5 (was 0.4), which follows `br-llm-clients-core` 0.7: the ports and types of the contract that the public API names are those of 0.5. The tests use `br-llm-clients-mock` 0.8 (dev-dependency, was 0.7), built on `br-llm-clients-core` 0.7.

### Changed

- A refusal now reaches the nodes as an error. From `br-llm-clients-core` 0.7, the clients return every refusal as that error and never as a response that ends in `ResponseEnding::Refusal`. So a refused ReAct step moves on to the next client of its fallback list, and the instance fails when no client is left; a refusal with text is no longer delivered as the answer. A refused critic call fails with `CallFailure::Client`, where it used to give `CallFailure::UnusableAnswer`. The `Refusal` arms of `exempt` (`src/step.rs`) and `unwrap_answer` (`src/generator_critic/answer.rs`) stay: they serve only clients older than that change, and the intent still makes such a critic answer one that cannot be unwrapped.
- The description of the `thinking` field of the critic answer is unchanged: "Think about the work before you judge it.". It is kept on purpose: the wording of this field decides how often a provider refuses the call as an extraction of its reasoning.

## 0.5.0 - 2026-12-02

Breaking minor (a new line in major 0), to the intent of minor 0.5. It follows `br-agentic-contract` 0.4, `br-llm-messages` 2.2 and `br-llm-clients-core` 0.6.

### Breaking

- `Worker::drain_at_start` is removed: `Worker::drain` now reads the incoming port and awaits the read before it drains, at Start and at each boundary.
- `Drained` gains `compactions_stored` (how many of the stored entries are Compaction entries) and `stored_other_than_compactions()`.
- Depends on `br-agentic-contract` 0.4, `br-llm-messages` 2.2 and `br-llm-clients-core` 0.6. The tests use `br-llm-clients-mock` 0.7 (dev-dependency) for the Compaction rules of a ReAct agent.

### Changed

- The incoming read is awaited at each boundary. At Start, after a tool run and after the closure of the AI turn of a final response (the drain of "Validated" in a generator-critic), the instance reads the incoming port, awaits that read, then drains the queue, before the next model call. Before, only the read at Start was awaited and the other boundaries started a read beside the loop and drained what an earlier read had given. The read is outside the timeout of a model call, and a cancel drops it.

### Added

- A Compaction entry that the incoming port gives is stored like any other incoming item, whole: in the open AI turn after a tool run, in a new input turn when no AI turn is open, and marked as read after it is stored. The copy keeps it, so the next projection for its agent starts at the checkpoint, as `br-llm-messages` states.
- ReAct agent: a drain after a final response that stores only Compaction entries starts no new pass. At Start, an input turn that holds only Compaction entries is not counted when the instance looks for a final response or a `BudgetExhausted` turn to end with no step.
- Generator-critic: a Compaction entry is stored under the generator as any item that is not a request item. It counts as a stored item (at Start it makes the first pass run; after "Validated" it starts a new pass), and the round counter and the programmatic-refusal counter do not change. The critic's projection holds no Compaction entry.

## 0.4.1 - 2026-11-25

### Fixed

- `Fault::detail` no longer gives a cause twice. A model fault read `the client failed: <client error>: <client error>`, because the fault's text already holds its source. A cause whose text the previous part holds is now left out.

## 0.4.0 - 2026-11-23

Breaking minor, to the sealed intent of minor 0.4, on `br-agentic-contract` 0.3.0. It opens its own line.

### Breaking

- The library defines no port. The seven ports it defined (`PromptPort`, `OutputSchemaPort`, `AuthorPort`, `ReactOutcomePort`, `GeneratorCriticOutcomePort`, `CriticRequestPort`, `ProgrammaticCriticPort`), with `CriticRequest`, `ProgrammaticVerdict`, `ReactOutcome`, `GeneratorCriticOutcome`, `Judgement` and `structured_reply`, are imported from `br-agentic-contract`; this crate no longer exports them.
- Removed: `FileSystem`, `SandboxPath`, `SandboxError`, the mail tools (`SEND_MAIL`, `GET_MAIL_FILES`, `Worker::mail_tools`), `Settings::file_system`, the workspace port argument of `Ports::new`, and `Fault::Sandbox`. A node no longer saves files at its end.
- `Ports::with_inbox` becomes `Ports::with_incoming`, `has_inbox` becomes `has_incoming` (`Ports`, `Worker`, `AgenticNode`), `WorkerParts::inbox` becomes `incoming`; the node uses `IncomingPort`, `IncomingContext` and `IncomingItem`.
- `ToolsPort::tools` gets a `RunContext`: the node builds it once at Start (instance, thread, main agent, author of the main seat, conversation id) and passes it, in place of the instance id.

### Added

- Received from `br-agentic-contract` 0.2: `Session` and `SessionError` (`Rules`, `WrongTurn`, `WrongMailEntry`, `Port`; converts from `ApplyError`, which the five public `apply_*` rules of the contract give), `Queue`, `store_at_boundary` with `Boundary`, `BoundaryError` and `MailEntryBuilder`, and `result`, `failed` and `cancelled`. `mail_documents` does not move: it goes to the harness.
- `MailEntries` stays in this crate: the boundary uses it.

### Tests

- The tests of the session, the boundary, the queue and the ending, with the test helpers `FailingIncoming` and `Flaky`, move here from `br-agentic-contract` 0.2 (`tests/react_end/building_blocks`).
- Removed with their subject: the tests of the mail tools, of the file system and the sandbox, of the workspace save at the end, of `mail_documents` and of the incoming `wait`, `send` and `documents`.
- Added: the run context of the tools port (ReAct agent and generator-critic), the conversion of `ApplyError` into `SessionError`, and the source scan that finds no port, no file system, no sandbox and no mail tool in the library.

## 0.3.0 - 2026-11-02

Implements the sealed intent of minor 0.3: a structured reply for the ReAct agent and the generator.

### Added

- `OutputSchemaPort` and `Ports::with_output_schema`: an optional port that gives, at Start, the `StructuredShape` of the agent that makes steps (label `agent` of a ReAct agent, `generator` of a generator-critic), or none. It is never called for the critic or the programmatic critic.
- With a shape, every step of that agent asks the client for `OutputMode::Structured(shape)`, a step that offers tools included. Without the port, or with no shape, steps ask for plain text as before.
- The structure rule: a final response of an agent that has a shape must hold a structured block. Otherwise the call is a failed call (`CallFailure::NoStructuredReply`): the next client of the list when the fallback covers the step, a fault otherwise. A refusal, a filter or an exhaustion is exempt; a response restored at Start is not checked.
- `ReactOutcome::structured_reply` and `GeneratorCriticOutcome::structured_reply`: the first structured block of the last response.
- Building blocks: `structured_reply`, `check_structure`, `Worker::with_shape`.

### Changed

- `CallFailure` has a new variant, `NoStructuredReply`: an exhaustive `match` on `CallFailure` must handle it.

## 0.2.0 - 2026-10-31

Rework to the sealed intent of minor 0.2, on `br-agentic-contract` 0.2.0.

### Removed

- `Fault::NoAuthor`, `Fault::Thread`; the `From` impls of `Fault` for the 0.1 `PortFault`, `ThreadError` and `BoundaryError`.
- `Outcome` (with `response`, `step_limit_reached`, `verdict`) and `OutcomePort`; `Ports::new` no longer takes the outcome port.
- `ReactAgent::with_author`, `ReactAgent::restart`, `GeneratorCritic::restart`, `GeneratorCritic::with_authors`, `with_generator_author`, `with_critic_author`, `with_critic_thinking_field`. The shape of the critic answer follows the `ThinkingExpectation` of the client of each attempt.
- `Worker::new`, `Worker::load`, `WorkerParts::author`, `WorkerParts::system`, `WorkerParts::tools`.
- The free function `mail_tools`; a worker gives its mail tools with `Worker::mail_tools`.

### Changed

- Every port returns `PortFuture` with `PortError`; `Fault::Port` holds a `PortError`, `Fault::Boundary` holds the 0.2 `BoundaryError`.
- `PromptPort::prompt` and `CriticRequest::text` use `String`; a blank value is a fault.
- `CriticRequestPort::request` takes the last model response of the generator; it is called once per round.
- `Ports::new(thread_port, agent_port, thread_access, prompt_port, tools_port, workspace_port)`.
- `ReactAgent::new(name, ports, settings, ReactSpec)`.
- `WorkerParts::inbox` is an `Option<Arc<dyn InboxPort>>`.
- `Worker::drain` gives `Drained { stored, request_stored }`.
- `Worker::close_turn` takes `&mut self` and an `&AiTurnRef`.
- `GeneratorCriticSpec` gains `generator_author`, `critic_author` and `outcome`.

### Added

- `Worker::open` (async, reads the conversation once), `Worker::conversation`, `Worker::steps_made`, `Worker::with_author`, `with_system`, `with_tools`, `Worker::mail_tools`, `Worker::drain_at_start`; `Drained`.
- `ReactSpec { fallback, outcome, author }`, `AuthorSource::{Fixed, Port}`, `AuthorPort`.
- `ReactOutcome` (`response`, `steps`, `step_limit_reached`) with `ReactOutcomePort`; `GeneratorCriticOutcome` (`response`, `judgement`, `iterations`, `step_limit_reached`) with `GeneratorCriticOutcomePort`; `Judgement::{Validated, Rejected, NotJudged}`.
- `RoundLimitEnding::{FinalGeneration (default), KeepRejectedGeneration, Fail}` and `GeneratorCritic::with_round_limit_ending`.
- The programmatic critic: `ProgrammaticCritic { port, author, refusal_limit }`, `ProgrammaticCriticPort`, `ProgrammaticVerdict::{Accept, Refuse}`, `ProgrammaticRefusalLimit`, `PROGRAMMATIC_CRITIC_LABEL`, `GeneratorCritic::with_programmatic_critic`.
- `Fault::{Session, ProgrammaticRefusal, BlankExplicitReason, CriticAtRoundLimit}`, `InvalidLimit::Refusals`.
- The crate README (also the crate documentation).

### Behaviour

- The conversation is read once at Start; the instance applies each write to its copy first and then hands it to the thread access.
- The queue is read at Start with an awaited read and later by one background read at a time, never awaited at a boundary; an error of a read or of a mark is not a fault.
- The thinking rule applies only to the calls the fallback covers; a refusal, a filter or an exhaustion without tool call is exempt.
- The round counter and the programmatic-refusal counter go back to 0 only when a request item is stored.
- All results of a tool run are opened before any call starts. Inbox errors in the mail tools are error results, never faults.
- The critic projection drops agent mails and runtime notices from input turns.
- A failed discard at `Result` is a fault of the instance, as `br-agentic-contract` 0.2.0 rules; this crate has no code for it.
- Web access is held in the settings but not enforced by this crate. No tool can reach the file system of the node: a `ToolCode` gets only its arguments, a cancel view and a result stream.
- All calls of a tool run start together: a call to a tool the node does not hold gets its error result after the real calls have started.
- `get_mail_files` gives each attachment name quoted, like the mail text, so a name written by the sender cannot forge a line of the result.

## 0.1.0 - 2026-10-29

First release: the agent nodes and their building blocks. It builds on `br-agentic-contract`, `br-graph-contract`, `br-llm-messages` and `br-llm-clients-core`.

### Added

- `ReactAgent<F>`: a node of kind `agentic` and subkind `react_agent`. One node runs the whole loop: step, tool round, drain, next step, until a final response. Builder: name, `Ports<F>`, `FallbackList`, `Settings` (step limit, `Timeouts`, `WebAccess`, `FileSystemMode`) and optionally `with_author`.
- `GeneratorCritic<F>`: a node of kind `agentic` and subkind `generator_critic`. A generator (a ReAct pass) and a critic (one structured call, no tool, no AI turn) share one thread. `GeneratorCriticSpec` holds the two `Ladder`s, the `RoundLimit` and the `CriticRequestSource` (`Fixed` or a `CriticRequestPort`); `with_authors`, `with_generator_author`, `with_critic_author`, `with_step_limit_ending(StepLimitEnding::{WithoutCriticCall, WithCriticCall})` (default: without) and `with_critic_thinking_field`.
- `Outcome` (last response, step-limit flag, verdict) with the `OutcomePort` and the `PromptPort` that the runner gives. `Ports<F>` groups the ports of the contract with these.
- The building blocks, public: `Worker` and `WorkerParts` (`step`, `tool_round`, `drain`, `close_turn`, `load`, `steps_remaining`), `Slot` (the settled client of a fallback list), `FallbackList`, `Ladder`, `ModelClient` (built with a required `ThinkingExpectation`), `check_thinking` / `holds_thinking` (the thinking rule), `warning_text` / `WARNING_WINDOW` (the warning near the limit), `mail_tools` with `SEND_MAIL` and `GET_MAIL_FILES`, and `FileSystem` and `SandboxPath`.
- `Fault`, `CallFailure` and `Stop`: the faults of an instance with their source chain.

### Behaviour to know

- A client that should think is declared by the runner; `br-llm-clients-core` gives no such report. The declaration is required: `ModelClient::new` takes a `ThinkingExpectation` (`Expected` or `NotExpected`) and has no default. The node never reads the settings of a client.
- The sealed intent asks the instance to enforce the web access and the sandbox. Version 0.1.0 holds the web access and the file system mode, loads the files at the start and saves them before `Result`, and enforces neither the web access nor the sandbox. A `ToolCode` receives only its arguments, a cancel view and a result stream, so no tool can reach the file system of the node. Until a later minor, the runner must give only tools that respect the web access.
- The critic request is added to the projected thread of the critic for one call only: into the last input turn when it shows no agent output, else in a new input turn. It is never stored.
- In a generator-critic the round counter goes back to 0 when a drain stores items, also a drain inside a pass; the critic of that round keeps the ladder entry read at the start of the pass.
- `get_mail_files` acts only on ids whose entry in the projected thread is an incoming agent mail; any other entry or an absent id gives a result with the error flag.
- After a tool round that leaves the AI turn at a boundary (no outstanding runtime call, no pending provider execution, no provider continuation) the drain stores the queue into the open AI turn; after any other tool round nothing is stored until the next boundary; at the start of a pass and after a final response it stores it where `store_at_boundary` puts it for an agent with no open AI turn (the last real input turn, else a new one).
