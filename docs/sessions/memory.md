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
| `PreloadMemoryTool` | before every model request, with the user's message, adding results to the system instruction |
| `ctx.search_memory(query)` | from a tool or callback, when your code decides |

## Services

`InMemoryMemoryService` matches keywords, like ADK Python's in-memory
service (without its mixed-script word splitting). For semantic search,
implement `MemoryService` over a vector store; the trait has two methods,
`add_session_to_memory` and `search_memory`.
