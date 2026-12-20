# Errors

Every fallible operation returns `adkit::Result<T>`, an alias for
`Result<T, adkit::Error>`. The enum is `#[non_exhaustive]`: match it with a
wildcard arm.

| Variant | Meaning | Typical cause |
|---|---|---|
| `SessionNotFound` | The addressed session does not exist. | `auto_create_session(false)` and a new session id |
| `SessionAlreadyExists` | `create_session` with an id already in use. | |
| `InvalidArgument` | A value the API does not accept. | an invalid agent, tool or node name; a broken graph; a setting the model provider refuses |
| `Serialization` | JSON could not be read or written. | a malformed eval file |
| `Configuration` | Missing or unusable configuration. | no API key; no artifact service; a missing `{key}` in an instruction |
| `Api { provider, status, code, message }` | A provider answered with an HTTP error. | a wrong model name, an expired key, rate limits |
| `Transport` | A request could not be sent or a response read. | network failures, timeouts |
| `InvalidResponse` | A provider returned data adkit could not interpret. | |
| `ModelError { code, message }` | The model answered with an error instead of content. | a safety block; returned by `Runner::ask` |
| `Storage` | A database or the file system failed. | |
| `Node { node, source }` | A graph node failed after any retries. | |
| `Workflow` | A graph rule was broken, or a reply answers no open request. | two outputs from one node |
| `Timeout` | An operation took longer than allowed. | a graph node's `timeout` |
| `LimitExceeded` | A configured limit was reached. | `max_llm_calls` |
| `Other` | An error from your code: a tool, callback or custom agent. | `Error::other(e)` |

## Errors that do not fail the turn

- A **tool's** error is sent to the model as `{"error": "..."}` and the turn
  continues; see [tool errors](../tools/index.md#errors).
- A **model's** refusal arrives as an event with `error_code` set; the event
  stream continues and `Runner::ask` turns it into `Error::ModelError`.
- A **compaction** failure is logged and the turn is unaffected.

Everything else (a callback, plugin or node error, a failed model request)
ends the turn's stream with the error.
