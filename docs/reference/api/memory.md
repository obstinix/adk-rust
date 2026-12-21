---
title: adkit::memory
description: "Memory: searchable knowledge from a user's past sessions."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::memory`

Memory: searchable knowledge from a user's past sessions.

The application decides when a session becomes memory by calling
[`MemoryService::add_session_to_memory`](#MemoryService.add_session_to_memory) (for example, at the end of a
conversation). Agents search it with the
[`LoadMemoryTool`](tool.md#LoadMemoryTool) (the model decides when),
the [`PreloadMemoryTool`](tool.md#PreloadMemoryTool) (every request),
or [`CallbackContext::search_memory`](agent.md#CallbackContext.search_memory).
Memory is per user: a search only sees that user's sessions in that app.

**Guides:** [Memory](../../sessions/memory.md)

**Uses types from:** [`session`](session.md), [`types`](types.md), [`platform`](platform.md), [`error`](error.md)

**Used by:** [`agent`](agent.md), [`runner`](runner.md)

| Traits | |
|---|---|
| [`MemoryService`](#MemoryService) | Storage and search for memory. |

| Structs | |
|---|---|
| [`InMemoryMemoryService`](#InMemoryMemoryService) | Keeps memory in process and searches it by keyword overlap. |
| [`MemoryEntry`](#MemoryEntry) | One remembered message. |

## `MemoryService` { #MemoryService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> MemoryService: Send + Sync + 'static</code></pre>

Storage and search for memory.

Methods return boxed futures so the trait can be used as
`Arc<dyn MemoryService>`.

**Required methods**{ .api-part }

### `add_session_to_memory` { #MemoryService.add_session_to_memory }

<pre class="api-sig" tabindex="0"><code><b>fn</b> add_session_to_memory(&amp;<b>self</b>, session: <a href="../session/#Session">Session</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;()&gt;&gt;</code></pre>

Adds (or refreshes) a session's events in the user's memory.

### `search_memory` { #MemoryService.search_memory }

<pre class="api-sig" tabindex="0"><code><b>fn</b> search_memory(
    &amp;<b>self</b>,
    app_name: String,
    user_id: String,
    query: String,
) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Vec&lt;<a href="#MemoryEntry">MemoryEntry</a>&gt;&gt;&gt;</code></pre>

Finds memories of `user_id` in `app_name` relevant to `query`.

**Implemented by:** [`InMemoryMemoryService`](#InMemoryMemoryService)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/memory/trait.MemoryService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/memory.rs){ .api-meta }

## `InMemoryMemoryService` { #InMemoryMemoryService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> InMemoryMemoryService { /* private fields */ }</code></pre>

Keeps memory in process and searches it by keyword overlap.

A search returns at most ten entries, the ones sharing the most words with
the query (ties in the order they were added). Words are runs of letters
and digits, compared case-insensitively. Meant for tests and prototypes;
unlike ADK Python's version it does not split mixed-script words (for
example Japanese text with embedded Latin words).

```rust
use adkit::memory::{InMemoryMemoryService, MemoryService};
use adkit::prelude::*;

let sessions = InMemorySessionService::new();
let mut session = sessions.create_session(CreateSessionRequest::new("app", "ada")).await?;
let said = Event::new(&Platform::system(), "turn-1", "user")
    .with_content(Content::user("I am allergic to nuts."));
sessions.append_event(&mut session, said).await?;

let memory = InMemoryMemoryService::new();
memory.add_session_to_memory(session).await?;
let found = memory.search_memory("app".into(), "ada".into(), "allergic".into()).await?;
assert_eq!(found[0].content.text(), "I am allergic to nuts.");
```

**Methods**{ .api-part }

### `new` { #InMemoryMemoryService.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

An empty service.

**Implements:** [`MemoryService`](#MemoryService), `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/memory/struct.InMemoryMemoryService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/memory.rs){ .api-meta }

## `MemoryEntry` { #MemoryEntry }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> MemoryEntry {
    <b>pub</b> content: <a href="../types/#Content">Content</a>,
    <b>pub</b> author: Option&lt;String&gt;,
    <b>pub</b> timestamp: Option&lt;<a href="../platform/#Timestamp">Timestamp</a>&gt;,
    <b>pub</b> id: Option&lt;String&gt;,
}</code></pre>

One remembered message.

**Fields**{ .api-part }

<span id="MemoryEntry.content"></span>`content: Content`
:   The remembered content.

<span id="MemoryEntry.author"></span>`author: Option<String>`
:   Who wrote it (`"user"` or an agent name), if known.

<span id="MemoryEntry.timestamp"></span>`timestamp: Option<Timestamp>`
:   When it was written, if known.

<span id="MemoryEntry.id"></span>`id: Option<String>`
:   An identifier, such as the source event id.

**Methods**{ .api-part }

### `new` { #MemoryEntry.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

An entry with the given content and no metadata.

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/memory/struct.MemoryEntry.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/memory.rs){ .api-meta }
