# br-agentic-harness

The logic of the harness of an agentic node. The sealed intent of the minor is in the BotResources libraries registry. This file says what the code gives.

- The harness sits between an agentic node and the runner that runs it. It is built from the harness ports of `br-agentic-harness-contract` that the runner gives, and it gives the node four node ports of `br-agentic-contract`: history, prompt, tools and incoming.
- It defines no port and no seam. It reads and writes nothing itself: every effect goes through a harness port. It knows no runner library, no service and no provider.
- It needs a Tokio runtime (the wait for the stored signal runs as a background task).
- A runner that needs no mail logic does not import it.

## Build

```text
let harness = Harness::builder(history, prompt, tools)
    .mail(mail)
    .sandbox(sandbox)
    .skills(skills)
    .web_access(web)
    .build();
```

`history` is a `HarnessHistory`, `prompt` a `PromptPort<F>`, `tools` a `ToolsPort<F>`; they are required. `mail`, `sandbox`, `skills` and `web_access` are optional. For an absent port the harness adds no tool and no prompt text, and does not fail. No mail port: no mail tool, and `incoming()` gives no mail and serves compaction only. No sandbox port: `open` and `close` do nothing to a sandbox, and `open` answers `StartKind::Fresh(FreshReason::NoSaveEver)`. The skills port is kept (`skills()`) and not used in 0.2.

| Accessor | Gives the node |
|---|---|
| `history()` | `Arc<dyn ThreadAccess>`: the behaviour of `HarnessHistory`; every entry read or written adds its mail ids to the mail set |
| `prompt()` | `Arc<dyn PromptPort<F>>`: the prompt of the runner, unchanged |
| `tools()` | `Arc<dyn ToolsPort<F>>`: the tools of the runner plus the two mail tools |
| `incoming()` | `Option<Arc<dyn IncomingPort>>`, always `Some` from 0.3: `items` from the mail port, with the compaction entry of the harness first; `mark_read` behind the stored signal (a compaction entry is never passed to the mail port) |
| `client(inner)` | `Arc<dyn Client>`: the client adapter around the model client of the node (see Compaction) |

`Harness` implements `RunLifecycle`; the runner calls `open(instance, turn, seed, policy)` and `close(instance, end)` towards it; `close` gives `Closed` (the compaction reports of the run and the first failure of close).

## Mail set and mail gate

- The mail set holds the ids of the mail entries (`AgentMail`) of each thread. It is filled only from the history of the run: on every `read`, `add_input_turn` and `add_entry` through the history adapter, once the write succeeded. Mail listed by the mail port is never added.
- `close` clears the mail set of every thread that the tools port saw for that instance (the thread of the run context of each tools call); a thread that no tools call named stays in the set. A mail of the thread is accepted again only after the history adapter reads or writes it again.
- `get_mail_files` accepts only an id of the mail set of the thread of the run context. Any other id gets the same error text, asks the mail port nothing and reveals nothing. The gate is not in `RunContext`; the harness keeps it.
- The incoming adapter marks a mail read through the mail port only after `stored(thread, entry)` answers `Stored`. `mark_read` returns at once; a background task waits and marks. `Dropped`, a fault, a refusal, an unknown entry or thread and a closed channel leave the mail unread, so that it comes again. The waiting tasks end when the last handle of the incoming port (the harness and every `Arc` clone given by `Harness::incoming()`) is dropped. A crash between the write and the mark can deliver a mail twice and cannot lose it; this holds for mail only.

## Tools

| Tool | What it does |
|---|---|
| `send_mail` | `to` (at least one agent), `subject`, `body`; optional `cc` and `attachments` (`name`, `document`). The author, the sender agent and the source conversation come from the run context. Answers with the id of the mail |
| `get_mail_files` | `mail_id`; gives each attachment as a text block, a binary one as its name and size. With an open box, also copies each attachment to `mail/{mail id}/{name}` of the work folder; a name that is not a safe relative path is not copied and the result says so |

Names, texts and answers are those of the mail tools of `br-agentic-nodes` 0.3. The mail tools are built per call of the tools port from the `RunContext` of that call. A runner tool that has the name of a mail tool makes the call refuse (`PortError::Refused`, naming the clash); nothing is dropped silently. A fault of the runner tools port is returned as is. A `RunContext` has only required fields, so it cannot lack a value a mail tool needs: there is no fault path for that case. An attachment whose name is empty, `.`, `..` or holds a path separator is not copied to the work folder (it is listed as left out; the text result is still given). Two concurrent opens of one instance open one box; the other is refused. An argument error or a port refusal is an error result of the tool, never a panic.

## Run lifecycle and rules between ports

- `open(instance, turn, seed, policy)`: a `CompactionPolicy` whose keep is not zero messages is refused and no run is kept. The policy stays with the harness for the run of the instance and never reaches the sandbox port. With a sandbox port: the harness builds one `OpenRequest` from the instance, the `WebAccess` given to the builder, the `TurnRef` and the `Seed`, and gives it to `SandboxPort::open`. The web access setting, the turn reference and the seed go unchanged; the harness reads no content of the seed, never enforces the web access setting and never adds one (`None` when the node gave none). `open` gives the runner the `StartKind` that the port answers, unchanged. A fault or refusal of the port is returned as it is (`OpenFault::ImageUnavailable` and `OpenFault::ImageFailing` stay distinct), no run is kept, and a later `open` of the instance is accepted. An instance already open, or opening, is refused and no second box is opened. With no sandbox port, `open` ignores the turn and the seed and answers `Fresh(NoSaveEver)`; it still keeps the policy, and an instance whose run is open is refused until it is closed. `close` gives the compaction reports of the run whatever the end, also when a step of close fails.
- `close`, with a sandbox port, kills each process registered with `track_background`, then, only when the end is `Completed`, saves the work folder, then releases the box. After `Failed` or `Cancelled` it kills and releases and never saves. The end is taken as the runner gives it. A save that the port refuses with `AlreadySaved` counts as done (the first save stays). Any other failure of a step is a failure of `close`; a failed step does not skip the next ones, and the first failure is returned. A `close` with no open box does nothing; a `close` of one instance never touches the box of another.
- `open` and `close` that meet: a dropped or cancelled `open` leaves no reservation and no box with the harness, so the instance can be opened again and a `close` finds nothing to end. A `close` that arrives while an `open` is in flight does not fail and keeps its end (the first end decides when two arrive); when the port answers that `open` with a box, the harness ends the box by the rule of that end (no background command to stop; save only after `Completed`; then release) and the `open` answers `PortError::Refused`, also when a step of that end fails (the failure of a step is not returned by the `open`). When the port answers the `open` with a fault, nothing is saved or released and the `open` returns the fault. Known limit, left for a later minor: a cancel that lands while the harness ends a box leaves the box open. This covers an `open` whose future is dropped after the port made the box and while the harness ends it (kill, save or release), and a plain `close` whose future is dropped during those steps, because the run is removed from the table before the end steps run. A `close` that met an `open` returns at once and ends nothing: the `open` ends that box, so only the dropped `open` can leave it.
- Deny by default: into the box go only the seed, the web access setting and the attachments of a mail that passes the gate of `get_mail_files`, and nothing else. The harness never writes the runner credential, a prompt, a tool or a skill file to the box.
- The harness cannot check three rules of the contract: a runner with internet holds no internal data in the box (runner author), the seed holds no runner credential (runner author), and a provider-side store of the work folder does not go around the per-thread authorization of Threads (provider).

## Compaction

How a runner wires it:

1. Build the node with `harness.client(model_client)`, `harness.incoming()`, `harness.history()`, `harness.prompt()` and `harness.tools()`.
2. Open the run with `open(instance, turn, seed, Some(policy))`: `CompactionPolicy::new(Instructions::new(base)?.with_custom(custom)).with_threshold(ContextTokens::new(n))`. No policy, or no threshold: the run behaves as in 0.2.
3. Read the reports in the `Closed` that `close` gives.
4. For a Job that only compacts: `harness.compact(CompactOrder::new(instructions), &run_context, &label, &snapshot, client, turn_id)` (`CompactionOrderCall`); no `open`, no `close`.

- The client adapter passes each call unchanged with the sink of the caller and gives the outcome back unchanged. It keeps, per agent of a run, the last request, the client below it and the usage of a successful answer. It relates a call to its agent by the reply entry that the node opened through `history().open_response`, and to its run by the thread of the `TurnRef` given at `open`; a call it cannot relate is passed on and not kept. What is kept is dropped at `close`.
- The measure, at each read of a run whose policy holds a threshold (a read starts with the batch that has no cursor): the input tokens of the last kept call (in the client family they already hold the cache read and cache write tokens, so these are not added again; the output tokens are not added, the answer is counted as text written since), plus the characters of what the history adapter saw written since and of the items of this read, divided by four. The characters are those of the text a client sends for the entries, as core renders them (`render_history`): the text of the messages, the name and arguments of a tool call, the content of a tool result, a summary, the thinking where it is sent; ids and keys do not count. For a mail item they are its subject, body and attachment names. No kept call, or no usage: no measure.
- Above the threshold, the read makes one summary call on the kept client: the kept request's system prompt, tools and thread followed by the entries written since, plain output, and the instruction (base, then `## Additional instructions` and the custom text). Native (`with_compaction`) when the client's capabilities declare compaction, else text (`with_last_user_text` and `with_tool_calls_forbidden`). Its own sink discards every delta.
- The compaction entry (summary, `covers_up_to` the last entry of that thread that is not a turn closure, replay material and producer for a native summary) is the first item of the read, before the mail; it comes again at each read until the node marks it. `Stored` is reported when the node writes it through the history adapter; an entry never written by `close` is `Failed`. After `NotMade` or `Failed` the run makes no other summary call; after a mark it measures again from a later call. A call that fails (a context too long included) keeps no usage, so it starts no compaction. A compaction never fails the read.
- An answer that gives no summary is `NotMade`, judged in this order: a refusal or a filtering is `Refused` whatever the answer holds, a tool call included (a client of `br-llm-clients-core` 0.7 or later gives every refusal as `ContentBlocked`, which is `Refused` too; the report holds no detail); then a tool call is `ToolCall` (the tool is not run); then an answer cut by the output limit is `OutputExhausted` (`ReplyUnusable` after the output limit too), also when it holds text or a compaction block; then an answer with no text (text summary) or no compaction block (native summary) is `NoSummary`. Any other client error is `Failed` with the error.
- The order call reads the thread, takes the prompt and the tools (with the mail tools) of the agent, projects the thread for the agent, makes the summary call on the given client, adds the compaction entry as the first entry of the given AI turn, and closes that turn completed. A projection that holds nothing for the agent is `NothingToSummarize`, with no call: no entry after its latest compaction entry, turn closures aside (the same rule holds during a run).

## Not in this version

The box tools (run, read, write, list), the description of the box in the prompt, the skill files in the box and the list of skills in the prompt. The harness builds no sandbox tool and no skills tool.

## Why

| Thing | Why it is the way it is |
|---|---|
| the mail set is per thread | a harness that serves several threads must not let a mail seen on one thread open the files on another |
| the mail set holds `AgentMail` entries only | a copy notice and a runtime notice carry no attachment the agent may fetch; an id outside the set fails closed |
| `mark_read` spawns a task | the node must not wait for the history; a task that outlives the harness would mark after the run ended, so the incoming adapter aborts its tasks when its last handle is dropped |
| an unknown answer is never `Stored` | a mail marked read before its entry is stored is lost on a crash |
| `track_background` exists | the port gives no list of processes and the harness builds no run tool in 0.2, so the runner that starts a background command tells the harness |
| `close` goes on after a failed step | a box that is not released is a leak; a folder that is not saved is lost work |
| save only after `Completed` | a failed or cancelled turn leaves a half-done folder; the next turn must not restore it |
| `AlreadySaved` is taken as done | a turn that closes twice, or a retried close, must not turn the first save into a failure |
| a `close` in flight is kept, not refused | the runner cannot know whether the box exists yet; the end it gave must still decide what is saved |
| the `open` answers a refusal when ending its box fails | the `close` that met the `open` already answered; the `open` was not served, whatever happened to its box |
| copy to `mail/{id}/{name}` | the place that the reference driver of `br-agentic-harness-contract` uses; the copy is best effort and the text result is always given |
| `RunContext` is only received | it is `#[non_exhaustive]`; the harness never builds one, the runner does with `RunContext::new`; the doc-test below proves that a struct literal does not compile outside its crate |

```compile_fail,E0639
# use br_agentic_contract::{InstanceId, RunContext, ThreadRef};
# use br_llm_messages::{AgentId, Author, ConversationId};
# fn literal(
#     instance: InstanceId,
#     thread: ThreadRef,
#     agent: AgentId,
#     author: Author,
#     conversation: ConversationId,
# ) -> RunContext {
RunContext { instance, thread, agent, author, conversation }
# }
```

## Install

Not on crates.io. Pin the git tag with the matching `version` beside it, and pin the other libraries on the same git URLs and tags as this crate, or the types split in two copies:

```toml
br-agentic-harness = { git = "https://github.com/BotResources/br-llm-graph-rs", package = "br-agentic-harness", tag = "br-agentic-harness/v0.4.1", version = "0.4.1" }
br-agentic-harness-contract = { git = "https://github.com/BotResources/br-llm-graph-rs", package = "br-agentic-harness-contract", tag = "br-agentic-harness-contract/v0.4.1", version = "0.4.1" }
br-agentic-contract = { git = "https://github.com/BotResources/br-llm-graph-rs", package = "br-agentic-contract", tag = "br-agentic-contract/v0.5.1", version = "0.5.1" }
br-graph-contract = { git = "https://github.com/BotResources/br-llm-graph-rs", package = "br-graph-contract", tag = "br-graph-contract/v0.1.0", version = "0.1.0" }
br-llm-clients-core = { git = "https://github.com/BotResources/br-llm-clients-rs", package = "br-llm-clients-core", tag = "br-llm-clients-core/v0.8.0", version = "0.8.0" }
br-llm-messages = { git = "https://github.com/BotResources/br-llm-messages-rs", package = "br-llm-messages", tag = "br-llm-messages/v2.2.0", version = "2.2.0" }
```
