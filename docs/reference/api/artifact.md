---
title: adkit::artifact
description: "Artifacts: named, versioned binary or text files attached to a session or a user."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::artifact`

Artifacts: named, versioned binary or text files attached to a session or
a user.

An artifact is a [`Part`](types.md#Part) (inline data, text or a file reference) saved
under a file name. Each save creates a new version, numbered from 0.
Names starting with `user:` are user-scoped: shared by all of that user's
sessions. Other names belong to one session.

Agents, tools and callbacks reach artifacts through their context
([`CallbackContext::save_artifact`](agent.md#CallbackContext.save_artifact)
and friends); saves are recorded in the emitted event's
[`EventActions::artifact_delta`](session.md#EventActions.artifact_delta).

**Guides:** [Artifacts](../../sessions/artifacts.md)

**Uses types from:** [`types`](types.md), [`error`](error.md)

**Used by:** [`agent`](agent.md), [`runner`](runner.md)

| Traits | |
|---|---|
| [`ArtifactService`](#ArtifactService) | Storage for artifacts. |

| Structs | |
|---|---|
| [`ArtifactKey`](#ArtifactKey) | Where an artifact lives: the owning app, user and (for session-scoped names) session, plus its file name. |
| [`FileArtifactService`](#FileArtifactService) | Keeps artifacts as files under a root directory. |
| [`InMemoryArtifactService`](#InMemoryArtifactService) | Keeps artifacts in memory. Data is lost when the value is dropped. |

| Constants | |
|---|---|
| [`USER_PREFIX`](#USER_PREFIX) | Prefix of user-scoped artifact names. |

## `ArtifactService` { #ArtifactService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> ArtifactService: Send + Sync + 'static</code></pre>

Storage for artifacts.

Methods return boxed futures so the trait can be used as
`Arc<dyn ArtifactService>`.

**Required methods**{ .api-part }

### `save_artifact` { #ArtifactService.save_artifact }

<pre class="api-sig" tabindex="0"><code><b>fn</b> save_artifact(&amp;<b>self</b>, key: <a href="#ArtifactKey">ArtifactKey</a>, artifact: <a href="../types/#Part">Part</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;i64&gt;&gt;</code></pre>

Saves a new version and returns its number (0 for the first save).
Only text, inline data and file references can be saved.

### `load_artifact` { #ArtifactService.load_artifact }

<pre class="api-sig" tabindex="0"><code><b>fn</b> load_artifact(&amp;<b>self</b>, key: <a href="#ArtifactKey">ArtifactKey</a>, version: Option&lt;i64&gt;) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Part">Part</a>&gt;&gt;&gt;</code></pre>

Loads the given version, or the latest when `version` is `None`.
Returns `Ok(None)` if the artifact or version does not exist.

### `list_artifact_keys` { #ArtifactService.list_artifact_keys }

<pre class="api-sig" tabindex="0"><code><b>fn</b> list_artifact_keys(
    &amp;<b>self</b>,
    app_name: String,
    user_id: String,
    session_id: Option&lt;String&gt;,
) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Vec&lt;String&gt;&gt;&gt;</code></pre>

File names visible to a session: its own artifacts plus the user's
`user:` artifacts, sorted. With `session_id: None`, only the user's.

### `delete_artifact` { #ArtifactService.delete_artifact }

<pre class="api-sig" tabindex="0"><code><b>fn</b> delete_artifact(&amp;<b>self</b>, key: <a href="#ArtifactKey">ArtifactKey</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;()&gt;&gt;</code></pre>

Deletes all versions of an artifact. Deleting a missing artifact is not
an error.

### `list_versions` { #ArtifactService.list_versions }

<pre class="api-sig" tabindex="0"><code><b>fn</b> list_versions(&amp;<b>self</b>, key: <a href="#ArtifactKey">ArtifactKey</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Vec&lt;i64&gt;&gt;&gt;</code></pre>

The existing version numbers, ascending.

**Implemented by:** [`FileArtifactService`](#FileArtifactService), [`InMemoryArtifactService`](#InMemoryArtifactService)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/artifact/trait.ArtifactService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/artifact.rs){ .api-meta }

## `ArtifactKey` { #ArtifactKey }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ArtifactKey {
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: String,
    <b>pub</b> session_id: Option&lt;String&gt;,
    <b>pub</b> filename: String,
}</code></pre>

Where an artifact lives: the owning app, user and (for session-scoped
names) session, plus its file name.

**Fields**{ .api-part }

<span id="ArtifactKey.app_name"></span>`app_name: String`
:   Application name.

<span id="ArtifactKey.user_id"></span>`user_id: String`
:   User id.

<span id="ArtifactKey.session_id"></span>`session_id: Option<String>`
:   Session id. Ignored for `user:` names; `None` makes any name
    user-scoped.

<span id="ArtifactKey.filename"></span>`filename: String`
:   File name, e.g. `report.pdf` or `user:avatar.png`.

**Methods**{ .api-part }

### `new` { #ArtifactKey.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(
    app_name: <b>impl</b> Into&lt;String&gt;,
    user_id: <b>impl</b> Into&lt;String&gt;,
    session_id: <b>impl</b> Into&lt;String&gt;,
    filename: <b>impl</b> Into&lt;String&gt;,
) -&gt; <b>Self</b></code></pre>

A session-scoped key (or user-scoped, if `filename` starts with `user:`).

### `for_user` { #ArtifactKey.for_user }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> for_user(
    app_name: <b>impl</b> Into&lt;String&gt;,
    user_id: <b>impl</b> Into&lt;String&gt;,
    filename: <b>impl</b> Into&lt;String&gt;,
) -&gt; <b>Self</b></code></pre>

A user-scoped key.

**Implements:** `Clone`, `Debug`, `Eq`, `Hash`, `Ord`, `PartialEq`, `PartialOrd`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/artifact/struct.ArtifactKey.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/artifact.rs){ .api-meta }

## `FileArtifactService` { #FileArtifactService }

<div class="requires" markdown><span>Feature `file-artifacts`</span></div>

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> FileArtifactService { /* private fields */ }</code></pre>

Keeps artifacts as files under a root directory.

```rust
use adkit::artifact::FileArtifactService;

let artifacts = FileArtifactService::new("./artifacts");
```

Layout, with every name percent-encoded so any app, user, session or
file name is a safe path component on every platform:

```text
<root>/<app>/<user>/user/<filename>/<version>.json        user: names
<root>/<app>/<user>/sessions/<session>/<filename>/<version>.json
```

Each version file holds the saved [`Part`](types.md#Part) as JSON. A save claims its
version number by creating the file exclusively, so concurrent saves
never overwrite each other, and writes it before it becomes visible
under its final name. The root directory is created on first save.

**Methods**{ .api-part }

### `new` { #FileArtifactService.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(root: <b>impl</b> Into&lt;PathBuf&gt;) -&gt; <b>Self</b></code></pre>

A service storing artifacts under `root`.

### `root` { #FileArtifactService.root }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> root(&amp;<b>self</b>) -&gt; &amp;Path</code></pre>

The root directory.

**Implements:** [`ArtifactService`](#ArtifactService), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/artifact/struct.FileArtifactService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/artifact/file.rs){ .api-meta }

## `InMemoryArtifactService` { #InMemoryArtifactService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> InMemoryArtifactService { /* private fields */ }</code></pre>

Keeps artifacts in memory. Data is lost when the value is dropped.

```rust
use adkit::artifact::{ArtifactKey, ArtifactService, InMemoryArtifactService};
use adkit::types::Part;

let artifacts = InMemoryArtifactService::new();
let key = ArtifactKey::new("app", "ada", "session-1", "report.txt");
assert_eq!(artifacts.save_artifact(key.clone(), Part::text("Draft")).await?, 0);
assert_eq!(artifacts.save_artifact(key.clone(), Part::text("Final")).await?, 1);
let latest = artifacts.load_artifact(key, None).await?;
assert_eq!(latest.unwrap().as_text(), Some("Final"));
```

**Methods**{ .api-part }

### `new` { #InMemoryArtifactService.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

An empty service.

**Implements:** [`ArtifactService`](#ArtifactService), `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/artifact/struct.InMemoryArtifactService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/artifact.rs){ .api-meta }

## `USER_PREFIX` { #USER_PREFIX }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> USER_PREFIX: &amp;str = "user:";</code></pre>

Prefix of user-scoped artifact names.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/artifact/constant.USER_PREFIX.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/artifact.rs){ .api-meta }
