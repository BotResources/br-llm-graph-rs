# br-agentic-nodes

The agentic nodes of a graph: a ReAct agent and a generator-critic, and the building blocks they are made of. A runner builds a node with the ports of `br-agentic-contract` and the model clients it already built; the node runs the loop.

The sealed intent of the minor is in the BotResources libraries registry. This file says what the code gives.

## Start here

- Entry point: `ReactAgent::new(name, ports, settings, ReactSpec { fallback, outcome, author })` or `GeneratorCritic::new(name, ports, settings, GeneratorCriticSpec { .. })`. Both are `Node<F>` of kind `agentic`. `Ports::new(thread, agent, access, prompt, tools)` groups the ports of `br-agentic-contract`; `with_incoming` gives the `IncomingPort`; `with_output_schema` gives the `OutputSchemaPort`, the shape of the structured reply of the agent that makes steps. The library defines no port: `PromptPort`, `AuthorPort`, `OutputSchemaPort`, `ReactOutcomePort`, `GeneratorCriticOutcomePort`, `CriticRequestPort`, `ProgrammaticCriticPort`, `ReactOutcome`, `GeneratorCriticOutcome`, `Judgement` and `structured_reply` come from `br-agentic-contract` 0.4. The crate follows `br-agentic-contract` 0.4, `br-llm-messages` 2.2 and `br-llm-clients-core` 0.7.
- A model client is a `ModelClient`: the client with the runner's `ThinkingExpectation` (no default). The declaration drives the shape of the critic answer only: `Expected` (the model reasons natively when it needs to: the answer is `is_validated` and `message`) or `NotExpected` (no native reasoning: the answer has a required `thinking` field first, where the node asks for the chain of thought of the model). `ModelClient::thinks_natively` reads it. No response is checked for a thinking block: a response without one is never a failure. A `FallbackList` holds at least one; a `Ladder` holds at least one list.
- Ports used, all of the contract and asynchronous (`PortFuture`, `PortError`): `PromptPort` (text), `AuthorPort` (text, refused by `br-llm-messages` when blank), `ReactOutcomePort`, `GeneratorCriticOutcomePort`, `CriticRequestPort`, `ProgrammaticCriticPort`, `OutputSchemaPort` (a `StructuredShape` or none). A prompt, an author name from a port or a critic-request text that is blank is a fault of the instance.
- Author names: `AuthorSource::Fixed(Author)` or `AuthorSource::Port(..)`, one per agent.
- Outcomes (of the contract, built by the node with their public constructors): `ReactOutcome` (response, steps made, step-limit flag) and `GeneratorCriticOutcome` (response, `Judgement::{Validated, Rejected, NotJudged}`, iterations, step-limit flag). Both give `structured_reply`: the first structured block of the last response, when it holds one.
- Generator-critic settings: `RoundLimit`, `StepLimitEnding::{WithoutCriticCall (default), WithCriticCall}`, `RoundLimitEnding::{FinalGeneration (default), KeepRejectedGeneration, Fail}`, `CriticRequestSource::{Fixed, Port}`, and optionally `ProgrammaticCritic { port, refusal_limit, author }` through `with_programmatic_critic`. Agent labels: `agent` for a ReAct agent; `generator`, `critic`, `programmatic_critic` for a generator-critic.
- Tests: the in-memory ports of `br-agentic-contract` (`memory`) are enough to run a node; `tests/nodes/common` holds a scripted model client and a rig.

## The building blocks

Public, so that a runner author can write a node of their own: `Worker` (opened with `WorkerParts`; `step`, `tool_round`, `drain` (the awaited incoming read, then the drain; it gives `Drained`), `close_turn`, `conversation`, `steps_made`, `steps_remaining`, `has_incoming`), `Session` (the copy of the conversation of a thread and the open objects; `SessionError`, which converts from the `ApplyError` of the contract rules), `Queue` (the incoming items in order of arrival, read batch after batch), `store_at_boundary` with `Boundary`, `BoundaryError` and `MailEntryBuilder` (the drain: skip what the conversation holds, store, mark as read), `result`, `failed` and `cancelled` (the three ends of an instance), `Slot` (the settled client of a fallback list), `check_structure`, `Worker::with_shape`, `warning_text` and `WARNING_WINDOW`, and `Fault`, `CallFailure` and `Stop`.

## What the node does

- The instance reads the conversation once, at Start, through the thread access, and keeps a copy that `br-llm-messages` rules. Every addition goes to the copy first and, only when the copy accepts it, to the thread access, awaited before the next one. A thread access that keeps nothing gives the same result.
- A model step projects the copy for the agent. The warning near the limit (at most 10 steps left, after a tool run) and the critic request are added to a projection only, never stored.
- The structure rule: when the output-schema port gave a shape for the agent, every step asks for it, and a final response with no structured block is a failed call (`CallFailure::NoStructuredReply`), handled by the fallback when the step is covered and a fault otherwise. A refusal, a filter or an exhaustion is exempt. The node does not check the block against the shape. The critic keeps its own shape and sees the structured reply of the generator as visible output.
- The incoming port is read with an awaited read at Start and at each boundary (start of a pass, after a tool run that left no provider continuation and no provider execution pending, after the closure of a final response), then the queue is drained, before the next model call. The read is outside the timeout of a model call. A read or a mark that fails is not a fault.
- A Compaction entry that the incoming port gives is stored and marked as read like any other item: in the open AI turn after a tool run, in a new input turn otherwise. The next projection for its agent starts at it (`br-llm-messages`). In a ReAct agent, a drain after a final response that stores only Compaction entries starts no new pass, and at Start an input turn that holds only Compaction entries is not counted when the agent looks for a final or `BudgetExhausted` turn to end with. In a generator-critic it counts as a stored item (it starts a pass) and changes no counter; the critic never sees it.
- The mail of an incoming item is built by this crate: the text carries the sender, the recipients, the subject, the body and the attachment names, and each text written by the sender is quoted and escaped.
- The instance builds one `RunContext` at Start (instance, thread, main agent, author of the main seat, conversation id) and gives it to `ToolsPort::tools`, once. The node has no mail tools, no file system and no sandbox: the harness owns them.
- A fault closes the open AI turn of the node `Failed`; a cancel closes it `Cancelled`; both discard the open objects, drop the running read and ignore the errors of these closures and discards.

## Why

| Thing | Why it is the way it is |
|---|---|
| `ModelClient::new` has no default `ThinkingExpectation` | `br-llm-clients-core` reports no thinking; the runner declares it, and the node never reads client settings |
| Ports give `String` for a prompt and an author name | the intent makes a blank value a fault of the instance, so the instance checks it |
| The read at a boundary is awaited | an item the incoming port gives, a Compaction entry included, is stored before the next model call; items that come later wait for the next boundary |
| Mail text quotes each sender text with `"`, `\` and control characters escaped | no subject, body, author name or attachment name can end its own part of the text block |
| The recipient author name is shown only for the agents of the node | the mail item carries identities only; the node knows only its own agents |
| The programmatic critic and the critic message are AI turns completed without being opened | the intent stores them as finished responses that no stream shows |
| The structure rule adds the response to a copy of its AI turn before it is completed | whether a response is final depends on the turn (provider executions still pending, the last ending), and a failed call must be discarded before the response reaches the conversation |
| `with_critic_thinking_field` is gone | the shape of the critic answer follows the runner's declaration for each client of the fallback |
| The web access is held, not enforced | a `ToolCode` receives only its arguments, a cancel view and a result stream, so the node has no hook on what a tool reaches |
