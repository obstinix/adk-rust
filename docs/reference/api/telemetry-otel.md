---
title: adkit::telemetry::otel
description: "OpenTelemetry export of adkit's spans (feature otel)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::telemetry::otel`

<div class="requires" markdown><span>Feature `otel`</span></div>

OpenTelemetry export of `adkit`'s spans (feature `otel`).

[`otlp_tracer_provider`](#otlp_tracer_provider) builds a tracer
provider that sends spans over OTLP (HTTP with protobuf) to the given
endpoint or, without one, where the standard `OTEL_EXPORTER_OTLP_*`
environment variables say (by default `http://localhost:4318/v1/traces`). [`layer`](#layer) turns a
provider into a `tracing` layer:

```rust
use tracing_subscriber::layer::SubscriberExt;

let provider = adkit::telemetry::otel::otlp_tracer_provider("my-agent", None)?;
let subscriber = tracing_subscriber::registry().with(adkit::telemetry::otel::layer(&provider));
tracing::subscriber::set_global_default(subscriber).expect("no other subscriber");
// ... run agents ...
provider.shutdown().ok(); // flushes the remaining spans
```

The exporter sends from a background thread with a blocking HTTP client,
so it works with any async runtime. Any other OpenTelemetry exporter can
be used with [`layer`](#layer) too.

**Guides:** [OpenTelemetry export](../../runtime/observability.md#opentelemetry-export)

**Uses types from:** [`error`](error.md)

| Functions | |
|---|---|
| [`layer`](#layer) | A `tracing` layer that records spans through `provider`, under the instrumentation scope `adkit`. |
| [`otlp_tracer_provider`](#otlp_tracer_provider) | A tracer provider exporting spans over OTLP/HTTP in batches, with `service.name` set to `service_name`. |

| Re-exports | |
|---|---|
| `TracerProvider` | From the `opentelemetry_sdk` crate. |

## `layer` { #layer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> layer&lt;S&gt;(provider: &amp;SdkTracerProvider) -&gt; OpenTelemetryLayer&lt;S, Tracer&gt;
<b>where</b>
    S: Subscriber + <b>for</b>&lt;'span&gt; LookupSpan&lt;'span&gt;,</code></pre>

A `tracing` layer that records spans through `provider`, under the
instrumentation scope `adkit`.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/telemetry/otel/fn.layer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/telemetry.rs){ .api-meta }

## `otlp_tracer_provider` { #otlp_tracer_provider }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> otlp_tracer_provider(service_name: &amp;str, endpoint: Option&lt;&amp;str&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;SdkTracerProvider&gt;</code></pre>

A tracer provider exporting spans over OTLP/HTTP in batches, with
`service.name` set to `service_name`.

`endpoint` is the full traces URL, such as
`http://collector:4318/v1/traces`; `None` reads
`OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` or `OTEL_EXPORTER_OTLP_ENDPOINT`.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/telemetry/otel/fn.otlp_tracer_provider.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/telemetry.rs){ .api-meta }
