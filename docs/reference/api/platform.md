---
title: adkit::platform
description: "Time and identifier sources."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::platform`

Time and identifier sources.

Every event id, session id and timestamp `adkit` creates comes from a
[`Platform`](#Platform). Production code uses [`Platform::system`](#Platform.system); tests inject a
[`ManualClock`](#ManualClock) and [`SequentialIds`](#SequentialIds) so event logs are reproducible.

**Guides:** [Reproducible event logs](../../testing/index.md#reproducible-event-logs)

**Used by:** [`agent`](agent.md), [`runner`](runner.md), [`session`](session.md), [`memory`](memory.md)

| Traits | |
|---|---|
| [`Clock`](#Clock) | A source of the current time. |
| [`IdGenerator`](#IdGenerator) | A source of unique identifiers for events and sessions. |

| Structs | |
|---|---|
| [`ManualClock`](#ManualClock) | A clock that only moves when told to. Intended for tests. |
| [`Platform`](#Platform) | A [`Clock`](#Clock) and an [`IdGenerator`](#IdGenerator), cheap to clone and share. |
| [`SequentialIds`](#SequentialIds) | Identifiers `"{prefix}-1"`, `"{prefix}-2"`, ... Intended for tests. |
| [`SystemClock`](#SystemClock) | The wall clock. |
| [`Timestamp`](#Timestamp) | A point in time, stored as seconds since the Unix epoch. |
| [`UuidV4`](#UuidV4) | Random UUID v4 identifiers. |

## `Clock` { #Clock }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Clock: Send + Sync + 'static</code></pre>

A source of the current time.

**Required methods**{ .api-part }

### `now` { #Clock.now }

<pre class="api-sig" tabindex="0"><code><b>fn</b> now(&amp;<b>self</b>) -&gt; <a href="#Timestamp">Timestamp</a></code></pre>

Returns the current time.

**Provided methods**{ .api-part }

### `sleep` { #Clock.sleep }

<pre class="api-sig" tabindex="0"><code><b>fn</b> sleep(&amp;<b>self</b>, duration: Duration) -&gt; BoxFuture&lt;'static, ()&gt;</code></pre>

Completes after `duration` of real time has passed.

Graph workflows use it to wait between retries of a failed node and to
time nodes out. The default implementation needs no async runtime: it
uses one timer thread shared by the whole process (`futures-timer`),
and dropping the future cancels the wait. Override it to use your
runtime's timer instead, for example `tokio::time::sleep`.

**Implemented by:** [`ManualClock`](#ManualClock), [`SystemClock`](#SystemClock)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/trait.Clock.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `IdGenerator` { #IdGenerator }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> IdGenerator: Send + Sync + 'static</code></pre>

A source of unique identifiers for events and sessions.

**Required methods**{ .api-part }

### `new_id` { #IdGenerator.new_id }

<pre class="api-sig" tabindex="0"><code><b>fn</b> new_id(&amp;<b>self</b>) -&gt; String</code></pre>

Returns a new identifier, distinct from every earlier one.

**Implemented by:** [`SequentialIds`](#SequentialIds), [`UuidV4`](#UuidV4)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/trait.IdGenerator.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `ManualClock` { #ManualClock }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> ManualClock { /* private fields */ }</code></pre>

A clock that only moves when told to. Intended for tests.

**Methods**{ .api-part }

### `new` { #ManualClock.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(start: <a href="#Timestamp">Timestamp</a>) -&gt; <b>Self</b></code></pre>

Creates a clock stopped at `start`.

### `advance` { #ManualClock.advance }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> advance(&amp;<b>self</b>, secs: f64)</code></pre>

Moves the clock forward by `secs` seconds.

### `set` { #ManualClock.set }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> set(&amp;<b>self</b>, t: <a href="#Timestamp">Timestamp</a>)</code></pre>

Sets the clock to `t`.

**Implements:** [`Clock`](#Clock), `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.ManualClock.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `Platform` { #Platform }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Platform { /* private fields */ }</code></pre>

A [`Clock`](#Clock) and an [`IdGenerator`](#IdGenerator), cheap to clone and share.

```rust
use adkit::platform::{ManualClock, Platform, SequentialIds, Timestamp};

let clock = ManualClock::new(Timestamp::from_secs_f64(1_000.0));
let platform = Platform::new(clock, SequentialIds::new("id"));
assert_eq!(platform.new_id(), "id-1");
assert_eq!(platform.new_id(), "id-2");
assert_eq!(platform.now().as_secs_f64(), 1_000.0);
```

**Methods**{ .api-part }

### `system` { #Platform.system }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> system() -&gt; <b>Self</b></code></pre>

The wall clock and random UUID v4 ids.

### `new` { #Platform.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(clock: <b>impl</b> <a href="#Clock">Clock</a>, ids: <b>impl</b> <a href="#IdGenerator">IdGenerator</a>) -&gt; <b>Self</b></code></pre>

A platform from the given clock and id generator.

### `from_arcs` { #Platform.from_arcs }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_arcs(clock: Arc&lt;<b>dyn</b> <a href="#Clock">Clock</a>&gt;, ids: Arc&lt;<b>dyn</b> <a href="#IdGenerator">IdGenerator</a>&gt;) -&gt; <b>Self</b></code></pre>

A platform from already-shared parts, so a test can keep a handle to
its [`ManualClock`](#ManualClock).

### `now` { #Platform.now }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> now(&amp;<b>self</b>) -&gt; <a href="#Timestamp">Timestamp</a></code></pre>

Returns the current time.

### `new_id` { #Platform.new_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new_id(&amp;<b>self</b>) -&gt; String</code></pre>

Returns a new unique identifier.

### `sleep` { #Platform.sleep }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> sleep(&amp;<b>self</b>, duration: Duration) -&gt; BoxFuture&lt;'static, ()&gt;</code></pre>

Completes after `duration`; see [`Clock::sleep`](#Clock.sleep).

**Implements:** `Clone`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.Platform.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `SequentialIds` { #SequentialIds }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SequentialIds { /* private fields */ }</code></pre>

Identifiers `"{prefix}-1"`, `"{prefix}-2"`, ... Intended for tests.

**Methods**{ .api-part }

### `new` { #SequentialIds.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(prefix: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Creates a generator whose ids start with `prefix`.

**Implements:** [`IdGenerator`](#IdGenerator), `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.SequentialIds.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `SystemClock` { #SystemClock }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SystemClock;</code></pre>

The wall clock.

**Implements:** [`Clock`](#Clock), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.SystemClock.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `Timestamp` { #Timestamp }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Timestamp(/* private */);</code></pre>

A point in time, stored as seconds since the Unix epoch.

Serializes as a JSON number of (fractional) seconds, matching the
`timestamp` field of ADK Python's `Event` and `Session.last_update_time`.

**Methods**{ .api-part }

### `EPOCH` { #Timestamp.EPOCH }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> EPOCH: <a href="#Timestamp">Timestamp</a></code></pre>

The Unix epoch.

### `from_secs_f64` { #Timestamp.from_secs_f64 }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> <b>fn</b> from_secs_f64(secs: f64) -&gt; <b>Self</b></code></pre>

Creates a timestamp from seconds since the Unix epoch.

### `as_secs_f64` { #Timestamp.as_secs_f64 }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> <b>fn</b> as_secs_f64(<b>self</b>) -&gt; f64</code></pre>

Returns the seconds since the Unix epoch.

### `from_system_time` { #Timestamp.from_system_time }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_system_time(t: SystemTime) -&gt; <b>Self</b></code></pre>

Converts a [`SystemTime`](https://doc.rust-lang.org/stable/std/time/struct.SystemTime.html). Times before the epoch become negative.

### `to_system_time` { #Timestamp.to_system_time }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> to_system_time(<b>self</b>) -&gt; SystemTime</code></pre>

Converts to a [`SystemTime`](https://doc.rust-lang.org/stable/std/time/struct.SystemTime.html).

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `PartialOrd`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.Timestamp.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }

## `UuidV4` { #UuidV4 }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> UuidV4;</code></pre>

Random UUID v4 identifiers.

**Implements:** [`IdGenerator`](#IdGenerator), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/platform/struct.UuidV4.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/platform.rs){ .api-meta }
