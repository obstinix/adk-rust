//! A [`SessionService`] backed by SQLite or PostgreSQL, through sqlx
//! (features `sqlite` and `postgres`).

use std::collections::BTreeMap;

use futures::future::BoxFuture;
use serde_json::Value;
use sqlx::any::{AnyPoolOptions, AnyRow};
use sqlx::{AnyPool, AssertSqlSafe, Row};

use super::{
    APP_PREFIX, CreateSessionRequest, Event, GetSessionRequest, ListSessionsRequest, Session,
    SessionKey, SessionService, StateScope, USER_PREFIX, apply_event,
};
use crate::platform::{Platform, Timestamp};
use crate::{Error, Result};

type StateMap = BTreeMap<String, Value>;

/// Keeps sessions in a SQL database: SQLite (feature `sqlite`) or
/// PostgreSQL (feature `postgres`).
///
/// ```no_run
/// use adkit::session::SqlSessionService;
///
/// # async fn demo() -> adkit::Result<()> {
/// // A SQLite file, created if missing:
/// let sessions = SqlSessionService::connect("sqlite://sessions.db?mode=rwc").await?;
/// // Or PostgreSQL:
/// let sessions = SqlSessionService::connect("postgres://user:pass@localhost/app").await?;
/// # Ok(())
/// # }
/// ```
///
/// [`connect`](Self::connect) creates the tables if they do not exist. They
/// are named `adk_*`:
///
/// - `adk_sessions`: one row per session, with its creation and update
///   times;
/// - `adk_events`: every stored event as JSON, in append order;
/// - `adk_session_state`, `adk_user_state`, `adk_app_state`: one row per
///   state key and scope, so concurrent writers to shared `app:` and `user:`
///   state never overwrite each other's other keys.
///
/// Appending an event (checking the session, storing the event, its state
/// delta and the new update time) runs in one transaction. Behaves like
/// [`InMemorySessionService`](super::InMemorySessionService) otherwise;
/// the same conformance tests run against both.
#[derive(Debug, Clone)]
pub struct SqlSessionService {
    pool: AnyPool,
    platform: Platform,
}

impl SqlSessionService {
    /// Connects to `url` (`sqlite:` or `postgres:`) and creates the tables
    /// if needed.
    ///
    /// SQLite allows one writer at a time, so a SQLite database is used
    /// through a single connection (which also makes `sqlite::memory:`
    /// work); PostgreSQL gets a pool of connections.
    pub async fn connect(url: &str) -> Result<Self> {
        sqlx::any::install_default_drivers();
        let mut options = AnyPoolOptions::new();
        if url.starts_with("sqlite:") {
            options = options
                .max_connections(1)
                .idle_timeout(None)
                .max_lifetime(None);
        }
        let pool = options.connect(url).await.map_err(storage)?;
        let service = SqlSessionService {
            pool,
            platform: Platform::default(),
        };
        service.create_tables().await?;
        Ok(service)
    }

    /// Takes session ids and creation times from `platform` instead of
    /// UUIDs and the wall clock.
    pub fn with_platform(mut self, platform: Platform) -> Self {
        self.platform = platform;
        self
    }

    /// Closes the connection pool.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    async fn create_tables(&self) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let postgres = tx.backend_name().eq_ignore_ascii_case("postgresql");
        if postgres {
            // Concurrent `CREATE TABLE IF NOT EXISTS` can collide in
            // PostgreSQL's catalog; serialize table creation across processes.
            sqlx::query("SELECT pg_advisory_xact_lock(4207110429)")
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
        }
        let serial = if postgres {
            "BIGSERIAL PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        let statements = [
            "CREATE TABLE IF NOT EXISTS adk_sessions (
                app_name TEXT NOT NULL,
                user_id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                create_time DOUBLE PRECISION NOT NULL,
                update_time DOUBLE PRECISION NOT NULL,
                PRIMARY KEY (app_name, user_id, session_id)
            )"
            .to_owned(),
            format!(
                "CREATE TABLE IF NOT EXISTS adk_events (
                    seq {serial},
                    app_name TEXT NOT NULL,
                    user_id TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    event_id TEXT NOT NULL,
                    event_time DOUBLE PRECISION NOT NULL,
                    event_json TEXT NOT NULL
                )"
            ),
            "CREATE INDEX IF NOT EXISTS adk_events_by_session
                ON adk_events (app_name, user_id, session_id, seq)"
                .to_owned(),
            "CREATE TABLE IF NOT EXISTS adk_session_state (
                app_name TEXT NOT NULL,
                user_id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                state_key TEXT NOT NULL,
                state_value TEXT NOT NULL,
                PRIMARY KEY (app_name, user_id, session_id, state_key)
            )"
            .to_owned(),
            "CREATE TABLE IF NOT EXISTS adk_user_state (
                app_name TEXT NOT NULL,
                user_id TEXT NOT NULL,
                state_key TEXT NOT NULL,
                state_value TEXT NOT NULL,
                PRIMARY KEY (app_name, user_id, state_key)
            )"
            .to_owned(),
            "CREATE TABLE IF NOT EXISTS adk_app_state (
                app_name TEXT NOT NULL,
                state_key TEXT NOT NULL,
                state_value TEXT NOT NULL,
                PRIMARY KEY (app_name, state_key)
            )"
            .to_owned(),
        ];
        for sql in statements {
            // Fixed statements; only the serial column type varies.
            sqlx::query(AssertSqlSafe(sql))
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn create(&self, req: CreateSessionRequest) -> Result<Session> {
        require_non_empty("app_name", &req.app_name)?;
        require_non_empty("user_id", &req.user_id)?;
        let session_id = match req.session_id.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => id.to_owned(),
            _ => self.platform.new_id(),
        };
        let key = SessionKey::new(&req.app_name, &req.user_id, &session_id);
        let now = self.platform.now();

        let mut tx = self.pool.begin().await.map_err(storage)?;
        let inserted = sqlx::query(
            "INSERT INTO adk_sessions (app_name, user_id, session_id, create_time, update_time)
             VALUES ($1, $2, $3, $4, $4)",
        )
        .bind(&key.app_name)
        .bind(&key.user_id)
        .bind(&key.session_id)
        .bind(now.as_secs_f64())
        .execute(&mut *tx)
        .await;
        if let Err(e) = inserted {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                return Err(Error::SessionAlreadyExists {
                    app_name: key.app_name,
                    user_id: key.user_id,
                    session_id: key.session_id,
                });
            }
            return Err(storage(e));
        }
        write_state(&mut tx, &key, &req.state).await?;
        let state = read_state(&mut tx, &key).await?;
        tx.commit().await.map_err(storage)?;
        Ok(Session {
            id: session_id,
            app_name: req.app_name,
            user_id: req.user_id,
            state,
            events: Vec::new(),
            last_update_time: now,
        })
    }

    async fn get(&self, req: GetSessionRequest) -> Result<Option<Session>> {
        let key = SessionKey {
            session_id: req.key.session_id.trim().to_owned(),
            ..req.key
        };
        let mut conn = self.pool.acquire().await.map_err(storage)?;
        let Some(update_time) = session_update_time(&mut conn, &key).await? else {
            return Ok(None);
        };

        let mut sql = String::from(
            "SELECT event_json FROM adk_events
             WHERE app_name = $1 AND user_id = $2 AND session_id = $3",
        );
        if req.after.is_some() {
            sql.push_str(" AND event_time >= $4");
        }
        sql.push_str(" ORDER BY seq DESC");
        if let Some(n) = req.num_recent_events {
            sql.push_str(&format!(" LIMIT {n}"));
        }
        // Only fixed clauses and an integer limit are added to the text.
        let mut query = sqlx::query(AssertSqlSafe(sql))
            .bind(&key.app_name)
            .bind(&key.user_id)
            .bind(&key.session_id);
        if let Some(after) = req.after {
            query = query.bind(after.as_secs_f64());
        }
        let rows = query.fetch_all(&mut *conn).await.map_err(storage)?;
        let mut events = rows
            .iter()
            .map(|row| {
                let json: String = row.try_get("event_json").map_err(storage)?;
                Ok(serde_json::from_str::<Event>(&json)?)
            })
            .collect::<Result<Vec<_>>>()?;
        events.reverse();

        let state = read_state(&mut conn, &key).await?;
        Ok(Some(Session {
            id: key.session_id,
            app_name: key.app_name,
            user_id: key.user_id,
            state,
            events,
            last_update_time: update_time,
        }))
    }

    async fn list(&self, req: ListSessionsRequest) -> Result<Vec<Session>> {
        let mut conn = self.pool.acquire().await.map_err(storage)?;
        let rows = match &req.user_id {
            Some(user) => {
                sqlx::query(
                    "SELECT user_id, session_id, update_time FROM adk_sessions
                 WHERE app_name = $1 AND user_id = $2 ORDER BY user_id, session_id",
                )
                .bind(&req.app_name)
                .bind(user)
                .fetch_all(&mut *conn)
                .await
            }
            None => {
                sqlx::query(
                    "SELECT user_id, session_id, update_time FROM adk_sessions
                 WHERE app_name = $1 ORDER BY user_id, session_id",
                )
                .bind(&req.app_name)
                .fetch_all(&mut *conn)
                .await
            }
        }
        .map_err(storage)?;
        let mut sessions = Vec::with_capacity(rows.len());
        for row in rows {
            let key = SessionKey::new(
                &req.app_name,
                row.try_get::<String, _>("user_id").map_err(storage)?,
                row.try_get::<String, _>("session_id").map_err(storage)?,
            );
            let update: f64 = row.try_get("update_time").map_err(storage)?;
            let state = read_state(&mut conn, &key).await?;
            sessions.push(Session {
                id: key.session_id,
                app_name: key.app_name,
                user_id: key.user_id,
                state,
                events: Vec::new(),
                last_update_time: Timestamp::from_secs_f64(update),
            });
        }
        // Same order as the in-memory service (by user, then session id),
        // independent of the database's collation.
        sessions.sort_by(|a, b| (&a.user_id, &a.id).cmp(&(&b.user_id, &b.id)));
        Ok(sessions)
    }

    async fn delete(&self, key: SessionKey) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        for table in ["adk_events", "adk_session_state", "adk_sessions"] {
            // `table` is one of three fixed names.
            sqlx::query(AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE app_name = $1 AND user_id = $2 AND session_id = $3"
            )))
            .bind(&key.app_name)
            .bind(&key.user_id)
            .bind(&key.session_id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn append(&self, session: &mut Session, event: Event) -> Result<Event> {
        if event.partial {
            return Ok(event);
        }
        let key = session.key();
        let mut tx = self.pool.begin().await.map_err(storage)?;
        if session_update_time(&mut tx, &key).await?.is_none() {
            return Err(Error::SessionNotFound {
                app_name: key.app_name,
                user_id: key.user_id,
                session_id: key.session_id,
            });
        }

        // An equal re-delivery (same id and fields) is a no-op.
        let mut trimmed = event.clone();
        trimmed
            .actions
            .state_delta
            .retain(|k, _| StateScope::of(k).0 != StateScope::Temp);
        let same_id = sqlx::query(
            "SELECT event_json FROM adk_events
             WHERE app_name = $1 AND user_id = $2 AND session_id = $3 AND event_id = $4",
        )
        .bind(&key.app_name)
        .bind(&key.user_id)
        .bind(&key.session_id)
        .bind(&trimmed.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(storage)?;
        for row in &same_id {
            let json: String = row.try_get("event_json").map_err(storage)?;
            if serde_json::from_str::<Event>(&json)? == trimmed {
                return Ok(trimmed);
            }
        }

        let event = apply_event(session, event);
        sqlx::query(
            "INSERT INTO adk_events (app_name, user_id, session_id, event_id, event_time, event_json)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&key.app_name)
        .bind(&key.user_id)
        .bind(&key.session_id)
        .bind(&event.id)
        .bind(event.timestamp.as_secs_f64())
        .bind(serde_json::to_string(&event)?)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        write_state(&mut tx, &key, &event.actions.state_delta).await?;
        sqlx::query(
            "UPDATE adk_sessions SET update_time = $4
             WHERE app_name = $1 AND user_id = $2 AND session_id = $3",
        )
        .bind(&key.app_name)
        .bind(&key.user_id)
        .bind(&key.session_id)
        .bind(event.timestamp.as_secs_f64())
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(event)
    }
}

fn storage(e: sqlx::Error) -> Error {
    Error::Storage(Box::new(e))
}

fn require_non_empty(name: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::InvalidArgument(format!("{name} must not be empty")))
    } else {
        Ok(())
    }
}

async fn session_update_time(
    conn: &mut sqlx::AnyConnection,
    key: &SessionKey,
) -> Result<Option<Timestamp>> {
    let row = sqlx::query(
        "SELECT update_time FROM adk_sessions
         WHERE app_name = $1 AND user_id = $2 AND session_id = $3",
    )
    .bind(&key.app_name)
    .bind(&key.user_id)
    .bind(&key.session_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(storage)?;
    row.map(|r| {
        r.try_get::<f64, _>("update_time")
            .map(Timestamp::from_secs_f64)
            .map_err(storage)
    })
    .transpose()
}

/// Stores each non-`temp:` entry of `delta` as a row of its scope's table.
async fn write_state(
    conn: &mut sqlx::AnyConnection,
    key: &SessionKey,
    delta: &StateMap,
) -> Result<()> {
    for (k, v) in delta {
        let value = serde_json::to_string(v)?;
        let query = match StateScope::of(k) {
            (StateScope::App, rest) => sqlx::query(
                "INSERT INTO adk_app_state (app_name, state_key, state_value) VALUES ($1, $2, $3)
                 ON CONFLICT (app_name, state_key) DO UPDATE SET state_value = excluded.state_value",
            )
            .bind(key.app_name.clone())
            .bind(rest.to_owned())
            .bind(value),
            (StateScope::User, rest) => sqlx::query(
                "INSERT INTO adk_user_state (app_name, user_id, state_key, state_value)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (app_name, user_id, state_key)
                 DO UPDATE SET state_value = excluded.state_value",
            )
            .bind(key.app_name.clone())
            .bind(key.user_id.clone())
            .bind(rest.to_owned())
            .bind(value),
            (StateScope::Session, _) => sqlx::query(
                "INSERT INTO adk_session_state (app_name, user_id, session_id, state_key, state_value)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (app_name, user_id, session_id, state_key)
                 DO UPDATE SET state_value = excluded.state_value",
            )
            .bind(key.app_name.clone())
            .bind(key.user_id.clone())
            .bind(key.session_id.clone())
            .bind(k.clone())
            .bind(value),
            (StateScope::Temp, _) => continue,
        };
        query.execute(&mut *conn).await.map_err(storage)?;
    }
    Ok(())
}

/// The session's own state plus the current `app:` and `user:` state.
async fn read_state(conn: &mut sqlx::AnyConnection, key: &SessionKey) -> Result<StateMap> {
    let mut state = StateMap::new();
    let mut add = |rows: Vec<AnyRow>, prefix: &str| -> Result<()> {
        for row in rows {
            let k: String = row.try_get("state_key").map_err(storage)?;
            let v: String = row.try_get("state_value").map_err(storage)?;
            state.insert(format!("{prefix}{k}"), serde_json::from_str(&v)?);
        }
        Ok(())
    };
    let session_rows = sqlx::query(
        "SELECT state_key, state_value FROM adk_session_state
         WHERE app_name = $1 AND user_id = $2 AND session_id = $3",
    )
    .bind(&key.app_name)
    .bind(&key.user_id)
    .bind(&key.session_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(storage)?;
    add(session_rows, "")?;
    let app_rows =
        sqlx::query("SELECT state_key, state_value FROM adk_app_state WHERE app_name = $1")
            .bind(&key.app_name)
            .fetch_all(&mut *conn)
            .await
            .map_err(storage)?;
    add(app_rows, APP_PREFIX)?;
    let user_rows = sqlx::query(
        "SELECT state_key, state_value FROM adk_user_state WHERE app_name = $1 AND user_id = $2",
    )
    .bind(&key.app_name)
    .bind(&key.user_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(storage)?;
    add(user_rows, USER_PREFIX)?;
    Ok(state)
}

impl SessionService for SqlSessionService {
    fn create_session(&self, req: CreateSessionRequest) -> BoxFuture<'_, Result<Session>> {
        Box::pin(self.create(req))
    }

    fn get_session(&self, req: GetSessionRequest) -> BoxFuture<'_, Result<Option<Session>>> {
        Box::pin(self.get(req))
    }

    fn list_sessions(&self, req: ListSessionsRequest) -> BoxFuture<'_, Result<Vec<Session>>> {
        Box::pin(self.list(req))
    }

    fn delete_session(&self, key: SessionKey) -> BoxFuture<'_, Result<()>> {
        Box::pin(self.delete(key))
    }

    fn append_event<'a>(
        &'a self,
        session: &'a mut Session,
        event: Event,
    ) -> BoxFuture<'a, Result<Event>> {
        Box::pin(self.append(session, event))
    }
}
