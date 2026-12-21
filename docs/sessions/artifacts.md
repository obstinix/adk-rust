# Artifacts

Artifacts are named, versioned files attached to a session or a user:
reports a tool produced, an uploaded document, an image. Each save creates a
new version, numbered from 0.

```rust
--8<-- "tests/snippets/sessions.rs:artifacts"
```

## Scope

- A name like `report.txt` belongs to the session.
- A name starting with `user:`, like `user:profile.png`, is shared by all of
  that user's sessions.

## Access

| From | Methods |
|---|---|
| tools and callbacks | `save_artifact(name, part)`, `load_artifact(name, version)`, `list_artifacts()` |
| the model | `LoadArtifactsTool`: lists artifacts in each request and loads the ones the model asks for |
| your code | the `ArtifactService` directly |

`load_artifact(name, None)` loads the latest version. Saves are recorded in
the event's `actions.artifact_delta` (name to version), so the history shows
which turn produced which version.

From your own code, for example to serve a download:

```rust
--8<-- "tests/snippets/sessions.rs:artifact-service"
```

An artifact is a `Part`: text, bytes with a media type
(`Part::inline_data("image/png", bytes)`) or the URI of a file.

## What the model sees

`LoadArtifactsTool` names the available artifacts in every request. When the
model loads one, its content is added to the next request only: text, JSON,
CSV and XML as text; images, audio, video and PDFs as data; anything else as a
short description. In a later turn the model has to load it again.

## Services

| Service | Feature | Stores |
|---|---|---|
| `InMemoryArtifactService` | none | in process memory |
| `FileArtifactService` | `file-artifacts` | files under a directory you choose |

Configure one on the runner with `.artifact_service(...)`. Without one,
artifact operations fail with `Error::Configuration`.

```rust
let artifacts = FileArtifactService::new("./artifacts");
let runner = Runner::builder("app", agent).artifact_service(artifacts).build()?;
```

File names, users and sessions are percent-encoded on disk, so a name cannot
leave the directory. Concurrent saves of one name each get their own version.
