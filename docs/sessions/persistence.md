# Persistent sessions

<div class="requires" markdown><span>Feature `sqlite` or `postgres`</span><span>Rust 1.94</span></div>

`SqlSessionService` stores sessions in SQLite or PostgreSQL through `sqlx`,
so conversations, state and paused graph workflows survive restarts.

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["sqlite"] }   # or "postgres"
```

```rust
--8<-- "tests/snippets/sql.rs:sqlite"
```

## Connection URLs

| Database | URL |
|---|---|
| SQLite file, created if missing | `sqlite:sessions.db?mode=rwc` |
| SQLite in memory | `sqlite::memory:` |
| PostgreSQL | `postgres://user:password@host:5432/database` |

`connect` creates the tables if they do not exist. SQLite allows one writer
at a time, so it is used through a single connection; PostgreSQL gets a
connection pool.

## Storage layout

- Tables `adk_sessions` and `adk_events`, one row per session and per event;
  each event is stored as ADK's JSON.
- State is stored one row per key, in separate tables for app, user and
  session state, so concurrent writers to shared `app:` and `user:` state do
  not lose each other's changes.
- `temp:` state is never written.

## Operations

- Keep database credentials out of source: read the URL from the
  environment.
- Back up the database as you would any other application data; sessions
  can contain everything users said.
- `close()` closes the pool before shutdown.

PostgreSQL support is tested in CI against a real PostgreSQL server.
