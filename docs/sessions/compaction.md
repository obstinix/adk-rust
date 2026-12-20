# Compaction

Long sessions eventually exceed a model's context window. Compaction
summarizes older turns so the model sees a summary in their place, as ADK's
sliding-window compaction does. The stored events are kept.

```rust
--8<-- "tests/snippets/sessions.rs:compaction"
```

## How it works

After each invocation, the runner checks whether `interval` new invocations
have completed since the last summary. If so, the summarizer summarizes
those invocations plus the `overlap` before them and the runner appends a
summary event.

When an LLM agent builds its request, each summary replaces the events it
covers. With `interval = 2` and `overlap = 1`, invocations 1–2 are
summarized together; after invocation 4, the next summary covers 2–4.

- A window never ends between a function call and its response.
- Compaction is best effort: if summarizing fails, the error is logged with
  `tracing` and the turn is unaffected.
- `LlmEventSummarizer` uses ADK Python's summary prompt; implement
  `EventsSummarizer` for your own.

## Not supported yet

ADK's token-threshold trigger, its check that a summary is actually shorter
than what it replaces, and recovery of long-running calls answered after
compaction.
