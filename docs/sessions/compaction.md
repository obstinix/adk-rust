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
- It runs after the turn's last event. A stream that is dropped before its end
  skips it; the next turn that runs to the end catches up.

## Choosing the numbers

`interval` is how many turns stay word for word before they are summarized;
`overlap` repeats the turns before them, so a topic that spans the border is
not cut in two. A small model is usually enough for the summaries: give
`LlmEventSummarizer` its own. `with_prompt_template` replaces ADK's prompt; the
text must contain `{conversation_history}`.

## Your own summarizer

Implement `EventsSummarizer`. Returning `Ok(None)` skips a compaction.

```rust
--8<-- "tests/snippets/sessions.rs:summarizer"
```

On the third turn the model receives "Earlier the user said: one / two" in
place of the first two turns, then the new message.

## Not supported yet

ADK's token-threshold trigger, its check that a summary is actually shorter
than what it replaces, and recovery of long-running calls answered after
compaction.
