---
title: adkit::telemetry
description: "Tracing spans."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::telemetry`

Tracing spans.

`adkit` emits `tracing` spans; it does not install a subscriber. Spans
follow the OpenTelemetry GenAI semantic conventions so that, with
`tracing-opentelemetry`, they export as standard GenAI spans:

| Span | `otel.name` | Fields |
|---|---|---|
| `invocation` | `invocation` | `app_name`, `user_id`, `session_id`, `invocation_id` |
| `invoke_agent` | `invoke_agent {agent}` | `gen_ai.operation.name`, `gen_ai.agent.name` |
| `chat` | `chat {model}` | `gen_ai.operation.name`, `gen_ai.request.model`, `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` |
| `execute_tool` | `execute_tool {tool}` | `gen_ai.operation.name`, `gen_ai.tool.name`, `gen_ai.tool.call.id` |

Spans nest: an invocation contains agent spans, which contain model and
tool spans. Prompts, responses and tool arguments are never recorded.
`chat` spans are of kind CLIENT (`otel.kind`), as the conventions specify
for calls to a model service; the others are INTERNAL.

With the `otel` feature, the `otel` module exports these spans over OTLP.

**Guides:** [Observability](../../runtime/observability.md)
