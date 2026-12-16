# Changelog

All notable changes to `br-agentic-harness-contract` are documented here. The git tag
`br-agentic-harness-contract/v{version}` releases the crate. Format follows
[Keep a Changelog](https://keepachangelog.com/); versions follow semver.
Release headings have the form `## X.Y.Z - date` — the release pipeline greps
the `## X.Y.Z` prefix to decide whether a version ships.

## 0.4.1 - 2026-12-16

Patch of the line 0.4. It follows `br-llm-clients-core` 0.8. No code change.

### Changed

- Depends on `br-llm-clients-core` 0.8.0 and `br-agentic-contract` 0.5.1, each pinned by its git tag. An importer that names a type of these libraries moves its own pins to the same tags with this version: two versions of one library give two copies of its types.

## 0.4.0 - 2026-12-14

Breaking minor (a new line in major 0), to the sealed intent of minor 0.4: it follows `br-agentic-contract` 0.5 and `br-llm-clients-core` 0.7, and changes nothing else from 0.3. No code change. Dependents to move: `br-agentic-harness`, `br-runner-jobs`, `br-runner-sandbox`, `br-runner-threads`, and every implementer of a port or of `RunLifecycle` or `CompactionOrderCall`.

### Changed

- Depends on `br-agentic-contract` 0.5 (was 0.4) and `br-llm-clients-core` 0.7 (was 0.6). The types of `br-agentic-contract` that the API names or re-exports (`ThreadAccess`, `RunContext`, `PortError`, `PortFuture`, `IncomingContext`, `IncomingBatch`, `WebAccess` and the others) and the `Client` of `CompactionOrderCall::compact` are those of these versions. Breaking: code that gives a type of `br-agentic-contract` 0.4 or of `br-llm-clients-core` 0.6 no longer compiles.

## 0.3.0 - 2026-12-02

Breaking minor 0.3 of the run lifecycle, to the sealed intent of minor 0.3: compaction, on `br-agentic-contract` 0.4.0, `br-llm-clients-core` 0.6.0 and `br-llm-messages` 2.2.0. The six ports, the stored signal and the sandbox values do not change. Dependents to move: `br-agentic-harness`, `br-runner-jobs`, `br-runner-sandbox`, `br-runner-threads`, and every implementer of `RunLifecycle`.

### Added

- `CompactionPolicy` (optional automatic threshold, keep, instructions), `CompactOrder`, `Instructions` (base, never blank, and optional custom), `EmptyInstruction`, `ContextTokens`, `Keep` (`Messages(n)`, default zero, non-exhaustive). Each is made by a constructor.
- `CompactionReport` (`Stored`, `NotMade`, `Failed`), `StoredCompaction`, `SummaryKind` (`Native`, `Text`), `NotMadeReason` (`ToolCall`, `Refused`, `OutputExhausted`, `NoSummary`, `NothingToSummarize`; non-exhaustive).
- `Closed`: the compaction reports of a run and the first failure of close.
- `CompactionOrderCall<F>`: the compaction order call, `compact(order, context, label, snapshot, client, turn) -> CompactionReport`. New dependency: `br-llm-clients-core` 0.6 (the `Client` of the call).
- Re-exports of `EntryId` and `Usage` of `br-llm-messages`.

### Changed

- `RunLifecycle::open` takes the `Option<CompactionPolicy>` of the run. Breaking.
- `RunLifecycle::close` gives `Closed` instead of `Result<(), PortError>`: the reports come also when an act of close fails. Breaking.

## 0.2.0 - 2026-11-26

Breaking minor of the sandbox port and of the run lifecycle, to the sealed intent of minor 0.2: the work folder of an agent can be kept from one turn to the next. The history, mail, skills, prompt and tools ports, the stored signal and the gate of `get_mail_files` do not change. Dependents to move: `br-agentic-harness`, `br-runner-jobs`, `br-runner-threads`. Every implementer of the sandbox port, such as a provider adapter, moves with this release to the new `open` and `save` signatures of the sandbox port, and to the new `RunLifecycle::open` signature where it implements the lifecycle.

### Added

- `OpenRequest` (`instance`, `web_access`, `turn`, `seed`; `#[non_exhaustive]`, made by `OpenRequest::new`, no image field), `Opened` (`box_id`, `start`), `TurnRef` (thread, agent, turn id, parent turn id), `SaveReceipt` (turn, time, raw size in bytes).
- `Seed`, `SeedEntry`, `SeedKind` (file, directory, symlink), `InvalidSeed` and `ContentHash`: no two entries with one path, the empty seed is valid, the content hash depends on the entries only and is frozen for the minor.
- `StartKind` (`Continued`, `Restored`, `Fresh`) and `FreshReason` (`NoSaveEver`, `SaveExpired`, `SaveFailed`, `RestoreFailed`, `StoreUnavailable`).
- `OpenFault` (`ImageUnavailable`, `ImageFailing`), carried as the cause of `PortError::Fault`, with `OpenFault::of(&PortError)` as the typed test; `AlreadySaved` with `AlreadySaved::is(&PortError)` and `AlreadySaved::refusal()`.
- Re-exports of `AgentId` and `TurnId` of `br-llm-messages`.
- In-memory sandbox: the saves of all boxes by thread, agent and turn; the `Continued` keep of a saved and released box; arrangements `expire_save`, `fail_save`, `fail_restore`, `forget_save`, `make_store_unavailable`, `end_keep`, `fail_next_open`, `hold_next_open` (`OpenHold`) and `set_clock`; lookups `seed` and `save_of`.

### Changed

- `SandboxPort::open` takes `&OpenRequest` and gives `Opened`; `SandboxPort::save` gives a `SaveReceipt`. Breaking.
- `RunLifecycle::open` takes the instance, the `TurnRef` and the `Seed` and gives the `StartKind`; without a sandbox the start is `Fresh(NoSaveEver)`. After `Failed` or `Cancelled` the harness releases the box and does not save. Breaking.
- `HarnessCall::SandboxOpen` holds the whole `OpenRequest`; `HarnessCall::SandboxWrite` holds the bytes written. A test can search a canary credential in the recorded open requests, writes and commands.
- `MemorySandbox` refuses a second `open` of an instance whose box is not released, and releases what a dropped `open` future claimed.
- New dependency: `sha2` (content hash).

### Fixed

- The rule "no runner credential in the box" has a test that searches a canary credential in the recorded writes, commands and open requests and in the files and the seed of the box.

### Documentation

- README: the open request, the seed, the start, the save, the errors of open, the lifecycle, rules 4 and 5, and the in-memory arrangements.

## 0.1.1 - 2026-11-23

Patch of minor 0.1, additive only.

### Added

- `MemorySandbox::files` and `MemorySandbox::writes`: the current content of a box and every write to it in order, so a test can assert that a value never reached a box.

### Fixed

- `MemoryHarnessHistory` answers `Stored` for an entry the conversation holds, also after `drop_entry` on it.

### Documentation

- README: the tests `mark_after_stored`, `lifecycle_order` and `rules` are contract examples, the proof of the harness rules is in `br-agentic-harness`; the `Network` type is described.

## 0.1.0 - 2026-11-23

First release, to the sealed intent of minor 0.1, on `br-agentic-contract` 0.3.0.

### Added

- `HarnessHistory`, a subtrait of `ThreadAccess` with `stored(thread, entry)`, and `StoredAnswer` (`Stored`, `Dropped`); `PromptPort` and `ToolsPort` re-exported.
- `MailPort` (`items`, `mark_read`, `send`, `documents`), `SkillsPort` with `SkillName` and `SkillSummary`, `SandboxPort` with `BoxId`, `ProcessId`, `Command`, `RunMode`, `CommandResult`, `RunOutcome`, and `FilePath`.
- `RunLifecycle` (`open`, `close`) and `RunEnd`.
- In-memory ports in `memory`: `MemoryHarnessHistory`, `MemoryMail`, `MemorySkills`, `MemorySandbox`, with `HarnessRecord` and `HarnessCall`.
