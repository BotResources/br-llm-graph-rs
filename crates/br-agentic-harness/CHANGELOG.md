# Changelog

All notable changes to `br-agentic-harness` are documented here. The git tag
`br-agentic-harness/v{version}` releases the crate. Format follows
[Keep a Changelog](https://keepachangelog.com/); versions follow semver.
Release headings have the form `## X.Y.Z - date` — the release pipeline greps
the `## X.Y.Z` prefix to decide whether a version ships.

## 0.4.1 - 2026-12-16

Patch of the line 0.4. It follows `br-llm-clients-core` 0.8. No code change.

### Changed

- Depends on `br-llm-clients-core` 0.8.0, `br-agentic-contract` 0.5.1 and `br-agentic-harness-contract` 0.4.1, each pinned by its git tag. An importer that names a type of these libraries moves its own pins to the same tags with this version: two versions of one library give two copies of its types.

## 0.4.0 - 2026-12-14

Breaking minor (a new line in major 0), to the sealed intent of minor 0.4: it follows `br-agentic-harness-contract` 0.4, `br-agentic-contract` 0.5 and `br-llm-clients-core` 0.7. Moves to `br-agentic-harness-contract` 0.4.0, `br-agentic-contract` 0.5.0 and `br-llm-clients-core` 0.7.0; tests on `br-llm-clients-mock` 0.8.0 and `br-agentic-nodes` 0.6.0. `br-llm-messages` stays 2.2.0 and `br-graph-contract` 0.1.0.

### Changed

- A summary answer that refuses is `NotMade(Refused)` whatever it holds, a tool call included: the ending is judged before the blocks. 0.3 gave `NotMade(ToolCall)` for a refusal that held a tool call. A client of core 0.7 gives every refusal as `ContentBlocked`, which already gave `Refused`; this rule holds for a client that gives the refusal as a response. Breaking in behaviour.
- `ContentBlocked` and `ReplyUnusable` of core 0.7 carry a field (`detail`, `max_output_tokens`); the reasons they give do not change, and the report `Refused` holds no detail.
- Depends on `br-agentic-harness-contract` 0.4, `br-agentic-contract` 0.5 and `br-llm-clients-core` 0.7. Breaking: code that gives it a type of `br-agentic-contract` 0.4, of `br-agentic-harness-contract` 0.3 or of `br-llm-clients-core` 0.6 no longer compiles.

## 0.3.0 - 2026-12-02

Breaking minor 0.3, to the sealed intent of minor 0.3: compaction. Moves to `br-agentic-harness-contract` 0.3.0, `br-agentic-contract` 0.4.0, `br-llm-messages` 2.2.0 and `br-llm-clients-core` 0.6.0; tests on `br-llm-clients-mock` 0.7.0 and `br-agentic-nodes` 0.5.0.

### Added

- `Harness::client(inner)` and `ClientAdapter`: observe the calls of the node, keep per agent of a run the last request, the client and the usage.
- Compaction during a run: the measure at each read, the one summary call (native or text, own sink), the compaction entry first in the read, `Stored` when the node writes it, `NotMade` and `Failed` reports, no second attempt in the run.
- The summary call reads the judgement of a client of the family as an answer: `ContentBlocked` gives `NotMade(Refused)`, `ReplyUnusable` gives `NotMade(OutputExhausted)` after the output limit and `NotMade(NoSummary)` otherwise; any other client error gives `Failed`.
- The measure counts the text a client sends for the entries written since and the entries read (the rendering of core), not their JSON form: a 25-character answer adds 6 tokens.
- The measure takes the input tokens of the last call as the reported context: the cache read and cache write tokens are parts of that count and are no longer added again, and the output tokens are no longer added on top of the text of the answer.
- Nothing to summarize: the thread holds nothing for the agent when no entry follows its latest compaction entry except turn closures (the closure of the compaction's own turn, a turn that holds only a failed closure). A second order with nothing new is `NotMade(NothingToSummarize)` with no call.
- A summary covers the thread up to its last entry that is not a turn closure. A thread store may make its own closure entry with an id of its own, so a compaction made after a final answer named an id the store never held and was refused (`unknown_reference`).
- `CompactionOrderCall` for `Harness`: the order flow (read, prompt, tools, project, call, add the entry that opens the AI turn, close completed).

### Changed

- `RunLifecycle::open` takes the `Option<CompactionPolicy>` of the run. A policy whose keep is not zero messages is refused and no run is kept. The policy is kept per instance and never reaches the sandbox port. Breaking.
- `RunLifecycle::close` gives `Closed`: the compaction reports of the run, whatever the end, and the first failure of close. Breaking.
- `incoming()` is always `Some`: with no mail port it gives no mail and serves compaction only.
- With no sandbox port, an `open` of an instance whose run is open is refused until it is closed, as the intent states for every open; 0.2 answered `Fresh(NoSaveEver)` again.

## 0.2.0 - 2026-11-26

Breaking minor, to the sealed intent of minor 0.2, on `br-agentic-contract` 0.3.0 and `br-agentic-harness-contract` 0.2.0: the work folder of an agent is kept from one turn to the next only when the turn completed. The crate moves to the tag `br-agentic-harness-contract/v0.2.0`; a runner that uses the harness resolves one copy of the contract.

### Changed

- `RunLifecycle::open` takes the instance, the `TurnRef` and the `Seed` and gives the `StartKind` that the sandbox port answers, unchanged. The harness builds one `OpenRequest` from the instance, the web access setting, the turn reference and the seed, and gives it to the sandbox port. With no sandbox port, `open` ignores the turn and the seed and gives `Fresh(NoSaveEver)`. Breaking.
- `close` saves the work folder only when the end is `Completed`. After `Failed` or `Cancelled` it stops the background commands and releases the box, and never saves. Breaking in behaviour.
- A save that the port refuses with `AlreadySaved` is taken as done in `close`; any other failure of the save is a failure of `close`.
- A `close` that arrives while an `open` is in flight keeps its end; when the port answers that `open` with a box, the box is ended by the rule of that end (a save only after `Completed`), then released. When two closes arrive, the first end decides. The `open` then answers `PortError::Refused`, also when a step of ending the box fails; the failure of that step is not returned by the `open`.

### Known limit

- 0.2.0 closes: an `open` whose future is dropped before the port answers (no reservation is kept, no box is made, a later `open` is accepted), and a `close` in flight during an `open` (the box is ended by the end of that `close`). Known limit, left for a later minor: a cancel that lands while a box is being ended leaves the box open. This covers an `open` whose future is dropped after the port made the box and while the box is ended, and a plain `close` whose future is dropped during the stop, save or release steps, because the run is removed from the table before those steps run. A `close` that met an `open` ends nothing: the `open` ends that box, so only the dropped `open` can leave it.

### Tests

- A fault of the sandbox port at `open` is returned unchanged, so `OpenFault::ImageUnavailable` and `OpenFault::ImageFailing` reach the runner as two distinct kinds. The code line is the same as in 0.1.1; the tests are new.
- The sandbox doubles move to the 0.2.0 port. New tests prove: the single open request and what it holds, the start kinds, the open faults, the save only after `Completed`, `AlreadySaved`, a dropped open, a close in flight (each end), two closes, a fault answered to an open that a close met, and the refusal that the open answers when ending its box fails.
- The credential test puts the canary in the prompt, a tool name and description, a mail, a skill and the history, and searches every call that reaches the sandbox port, its files, its saves and its seed.

## 0.1.1 - 2026-11-23

Patch of the audit of 0.1.0 (findings F1, F2, F3, F6); no public surface change.

### Fixed

- A dropped or cancelled `open` gave its reservation back never, so every later `open` of the instance was refused; a reservation guard now releases it.
- A `close` during an `open` in flight found no run and the box that `open` then committed was never released; that `open` now saves and releases the box and answers `PortError::Refused`.
- `close` clears the mail set of the threads of the instance (see the README).

### Tests

- A doc-test proves that `RunContext` cannot be built by a struct literal outside its crate (`E0639`).
- The credential test is rewritten: the secret is in the prompt text, a tool name, a mail subject and body, an attachment name and an attachment body; every sandbox call is asserted on its full content.

## 0.1.0 - 2026-11-23

First release, to the sealed intent of minor 0.1, on `br-agentic-contract` 0.3.0 and `br-agentic-harness-contract` 0.1.0.

### Added

- `Harness` and `HarnessBuilder`: built from the history, prompt and tools ports of a runner, with the mail, skills and sandbox ports optional; it gives the node the history, prompt, tools and incoming ports.
- `HistoryAdapter`, `PromptAdapter`, `ToolsAdapter` and `IncomingAdapter`; the history adapter fills the mail set from the first read and every write.
- The mail tools `send_mail` and `get_mail_files` (`SEND_MAIL`, `GET_MAIL_FILES`), which replace those of `br-agentic-nodes` 0.3; `get_mail_files` fails closed on an id outside the mail set.
- The mail gate: a mail is marked read only after the stored signal says `Stored`, in the background; `Dropped`, an unknown entry or thread, a closed channel, a fault and a refusal leave it unread.
- `RunLifecycle` for `Harness`: `open` passes the web access setting unchanged; `close` stops the tracked background commands, saves the work folder and releases the box, whatever the cause. `Harness::track_background` registers a background command of an open instance.
