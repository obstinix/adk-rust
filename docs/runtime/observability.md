# Observability

adkit records what it does as [`tracing`](https://docs.rs/tracing) spans. It
installs no subscriber, so spans go wherever your application sends them:
logs, `tokio-console`, or OpenTelemetry.

## Spans

Spans follow the OpenTelemetry GenAI semantic conventions:

| Span | Name | Fields |
|---|---|---|
| invocation | `invocation` | `app_name`, `user_id`, `session_id`, `invocation_id` |
| agent | `invoke_agent {agent}` | `gen_ai.operation.name`, `gen_ai.agent.name` |
| model call | `chat {model}` | `gen_ai.request.model`, `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` |
| tool call | `execute_tool {tool}` | `gen_ai.tool.name`, `gen_ai.tool.call.id` |

Spans nest: an invocation contains agent spans, which contain model and tool
spans. **Prompts, responses and tool arguments are never recorded**, so
traces do not copy user data.

## Logging

Any `tracing` subscriber works. With `tracing-subscriber` and its `env-filter`
feature:

```rust
tracing_subscriber::fmt().with_env_filter("adkit=debug").init();
```

adkit also logs warnings for things that did not fail the turn:

| Message | Means |
|---|---|
| `model request failed; retrying` | a passing error; the request is sent again |
| `workflow node failed; retrying` | a graph node failed and its policy allows another attempt |
| `event compaction failed` | the summary could not be made; the turn is unaffected |
| `could not store the compaction summary` | the summary was made but not saved |
| `A2A agent run failed` | details of an error that remote callers do not see |

Your own spans and events inside tools and callbacks land in the surrounding
adkit span, so a log line from a tool carries its session and turn.

## Counting tokens

Every model response's event has `usage_metadata`, as the provider reported it.
The spans carry the same numbers. To keep totals per user, or enforce a budget,
use [a plugin](../reference/examples.md#a-token-budget-per-user).

## OpenTelemetry export

<div class="requires" markdown><span>Feature `otel`</span></div>

The `otel` feature exports the spans over OTLP/HTTP to any OpenTelemetry
collector, Jaeger, Grafana Tempo, Honeycomb or a cloud tracing service:

```rust
--8<-- "tests/snippets/otel.rs:otel"
```

The exporter sends from a background thread, so it works with any async
runtime. Call `provider.shutdown()` before the process exits to send the
remaining spans.
