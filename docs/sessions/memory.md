# Memory

Memory makes past sessions searchable, so an agent can recall what a user
said in an earlier conversation. The application decides when a session
becomes memory.

```rust
--8<-- "tests/snippets/sessions.rs:memory"
```

## Adding to memory

Call `MemoryService::add_session_to_memory(session)`, for example when a
conversation ends. Memory is per application and user: a search only sees
that user's sessions in that application.

## Searching

| Way | When it searches |
|---|---|
| `LoadMemoryTool` | when the model calls `load_memory(query)` |
| `PreloadMemoryTool` | before every model request, with the user's message; results go into the request just before it |
| `ctx.search_memory(query)` | from a tool or callback, when your code decides |

An agent can have both tools: `PreloadMemoryTool` for what is obviously
relevant, `LoadMemoryTool` for what the model decides to look up.

```rust
--8<-- "tests/snippets/tools.rs:preload"
```

Preloaded memories are part of the request only. They are not stored in the
session, so they do not pile up in its history.

## Services

`InMemoryMemoryService` matches keywords, like ADK Python's in-memory
service (without its mixed-script word splitting), and returns at most ten
entries. It suits tests and prototypes: everything is lost when the process
ends.

## Your own service

For semantic search, implement `MemoryService` over a vector store. The trait
has two methods; both must keep users apart.

```rust
--8<-- "tests/snippets/sessions.rs:memory-service"
```

Without a memory service on the runner, `ctx.search_memory` fails with
`Error::Configuration`; from `LoadMemoryTool` that error goes to the model.
