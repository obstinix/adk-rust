//! Behavior every `SessionService` must have: one conformance suite, run
//! against each backend that is compiled in.
//!
//! - in-memory: always;
//! - SQLite (feature `sqlite`): a fresh temporary database per test;
//! - PostgreSQL (feature `postgres`): the database at
//!   `ADKIT_TEST_POSTGRES_URL`; the tests are skipped when it is unset,
//!   unless `ADKIT_REQUIRE_POSTGRES` is set (as in CI).
//!
//! Every test uses its own app-name prefix, so tests can share a database.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use adkit::platform::{ManualClock, SequentialIds};
use adkit::prelude::*;
use adkit::session::StateScope;
use proptest::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    service: Arc<dyn SessionService>,
    clock: Arc<ManualClock>,
    events: Platform,
    prefix: String,
}

impl Fixture {
    /// The app name `name`, made unique to this test.
    fn app(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn platforms() -> (Arc<ManualClock>, Platform, Platform) {
    let clock = Arc::new(ManualClock::new(Timestamp::from_secs_f64(1000.0)));
    let sessions = Platform::from_arcs(clock.clone(), Arc::new(SequentialIds::new("session")));
    let events = Platform::from_arcs(clock.clone(), Arc::new(SequentialIds::new("event")));
    (clock, sessions, events)
}

fn unique_prefix() -> String {
    format!(
        "t{}-{}-",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

async fn in_memory() -> Option<Fixture> {
    let (clock, sessions, events) = platforms();
    Some(Fixture {
        service: Arc::new(InMemorySessionService::with_platform(sessions)),
        clock,
        events,
        prefix: unique_prefix(),
    })
}

#[cfg(feature = "sqlite")]
async fn sqlite() -> Option<Fixture> {
    use adkit::session::SqlSessionService;
    let (clock, sessions, events) = platforms();
    let prefix = unique_prefix();
    let path = std::env::temp_dir().join(format!("adkit-{prefix}sessions.db"));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite:{}?mode=rwc", path.display()).replace('\\', "/");
    let service = SqlSessionService::connect(&url)
        .await
        .expect("sqlite connects")
        .with_platform(sessions);
    Some(Fixture {
        service: Arc::new(service),
        clock,
        events,
        prefix,
    })
}

#[cfg(feature = "postgres")]
async fn postgres() -> Option<Fixture> {
    use adkit::session::SqlSessionService;
    let Ok(url) = std::env::var("ADKIT_TEST_POSTGRES_URL") else {
        // CI sets ADKIT_REQUIRE_POSTGRES so these tests cannot silently skip.
        assert!(
            std::env::var_os("ADKIT_REQUIRE_POSTGRES").is_none(),
            "ADKIT_REQUIRE_POSTGRES is set but ADKIT_TEST_POSTGRES_URL is not"
        );
        eprintln!("ADKIT_TEST_POSTGRES_URL is not set; skipping");
        return None;
    };
    let (clock, sessions, events) = platforms();
    let service = SqlSessionService::connect(&url)
        .await
        .expect("postgres connects")
        .with_platform(sessions);
    Some(Fixture {
        service: Arc::new(service),
        clock,
        events,
        prefix: format!("{}{}-", unique_prefix(), uuid_like()),
    })
}

/// Distinguishes runs that share a PostgreSQL database.
#[cfg(feature = "postgres")]
fn uuid_like() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{nanos:x}")
}

fn event(f: &Fixture, author: &str) -> Event {
    Event::new(&f.events, "inv-1", author)
}

async fn get(f: &Fixture, key: &SessionKey) -> Session {
    f.service
        .get_session(GetSessionRequest::new(key.clone()))
        .await
        .unwrap()
        .expect("session exists")
}

async fn create(f: &Fixture, req: CreateSessionRequest) -> Session {
    f.service.create_session(req).await.unwrap()
}

// ---- create -----------------------------------------------------------------

async fn create_generates_id_and_timestamp(f: Fixture) {
    let s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    assert_eq!(s.id, "session-1");
    assert_eq!(s.app_name, f.app("app"));
    assert_eq!(s.user_id, "u1");
    assert_eq!(s.last_update_time.as_secs_f64(), 1000.0);
    assert!(s.events.is_empty());
    assert_eq!(get(&f, &s.key()).await.last_update_time, s.last_update_time);
}

async fn create_uses_trimmed_given_id_and_rejects_duplicates(f: Fixture) {
    let s = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1").with_session_id("  s1 "),
    )
    .await;
    assert_eq!(s.id, "s1");
    let err = f
        .service
        .create_session(CreateSessionRequest::new(f.app("app"), "u1").with_session_id("s1"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::SessionAlreadyExists { .. }), "{err}");

    // Same id for a different user or app is fine.
    for (app, user) in [(f.app("app"), "u2"), (f.app("other"), "u1")] {
        create(
            &f,
            CreateSessionRequest::new(app, user).with_session_id("s1"),
        )
        .await;
    }
}

async fn blank_session_id_is_generated(f: Fixture) {
    let s = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1").with_session_id("   "),
    )
    .await;
    assert_eq!(s.id, "session-1");
}

async fn create_rejects_empty_names(f: Fixture) {
    for (app, user) in [("", "u"), ("a", ""), ("  ", "u")] {
        let err = f
            .service
            .create_session(CreateSessionRequest::new(app, user))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)), "{err}");
    }
}

async fn initial_state_is_split_by_scope(f: Fixture) {
    let s = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1")
            .with_session_id("s1")
            .with_state("topic", "rust")
            .with_state("user:name", "Ada")
            .with_state("app:version", 3)
            .with_state("temp:scratch", true),
    )
    .await;
    assert_eq!(s.state["topic"], "rust");
    assert_eq!(s.state["user:name"], "Ada");
    assert_eq!(s.state["app:version"], 3);
    assert!(
        !s.state.contains_key("temp:scratch"),
        "temp state is never stored"
    );

    // A second session of the same user sees user: and app: but not topic.
    let s2 = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    assert_eq!(s2.state.get("user:name"), Some(&json!("Ada")));
    assert_eq!(s2.state.get("app:version"), Some(&json!(3)));
    assert_eq!(s2.state.get("topic"), None);

    // Another user sees only app:.
    let s3 = create(&f, CreateSessionRequest::new(f.app("app"), "u2")).await;
    assert_eq!(s3.state.get("app:version"), Some(&json!(3)));
    assert_eq!(s3.state.get("user:name"), None);

    // Another app sees nothing.
    let s4 = create(&f, CreateSessionRequest::new(f.app("other"), "u1")).await;
    assert!(s4.state.is_empty());
}

// ---- append -----------------------------------------------------------------

async fn append_persists_event_and_scoped_state(f: Fixture) {
    let mut s = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1").with_session_id("s1"),
    )
    .await;
    f.clock.advance(5.0);

    let e = event(&f, "agent")
        .with_content(Content::model("hi"))
        .with_state("count", 1)
        .with_state("user:pref", "dark")
        .with_state("app:hits", 10)
        .with_state("temp:t", "x");
    let stored = f.service.append_event(&mut s, e).await.unwrap();

    // Caller's session object sees everything, including temp: for this invocation.
    assert_eq!(s.state["temp:t"], "x");
    assert_eq!(s.state["count"], 1);
    assert_eq!(s.events.len(), 1);
    assert_eq!(s.last_update_time.as_secs_f64(), 1005.0);

    // The stored event and the stored session never contain temp:.
    assert!(!stored.actions.state_delta.contains_key("temp:t"));
    let fresh = get(&f, &s.key()).await;
    assert_eq!(fresh.events, vec![stored]);
    assert!(!fresh.state.contains_key("temp:t"));
    assert_eq!(fresh.state["count"], 1);
    assert_eq!(fresh.state["user:pref"], "dark");
    assert_eq!(fresh.state["app:hits"], 10);
    assert_eq!(fresh.last_update_time.as_secs_f64(), 1005.0);

    // Shared scopes reach other sessions.
    let other_session = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    assert_eq!(other_session.state["user:pref"], "dark");
    assert_eq!(other_session.state.get("count"), None);
    let other_user = create(&f, CreateSessionRequest::new(f.app("app"), "u2")).await;
    assert_eq!(other_user.state["app:hits"], 10);
    assert_eq!(other_user.state.get("user:pref"), None);
}

async fn partial_events_are_not_stored(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    let e = event(&f, "agent").with_partial(true).with_state("k", 1);
    let out = f.service.append_event(&mut s, e.clone()).await.unwrap();
    assert_eq!(out, e);
    assert!(s.events.is_empty());
    let fresh = get(&f, &s.key()).await;
    assert!(fresh.events.is_empty());
    assert!(fresh.state.is_empty());
}

async fn equal_redelivery_is_idempotent(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    let e = event(&f, "agent").with_state("app:counter", 1);
    f.service.append_event(&mut s, e.clone()).await.unwrap();
    let mut stale_copy = get(&f, &s.key()).await;
    f.service
        .append_event(&mut stale_copy, e.clone())
        .await
        .unwrap();
    assert_eq!(get(&f, &s.key()).await.events.len(), 1);

    // Same id but different content is a different event and is stored.
    let mut different = e;
    different.content = Some(Content::model("changed"));
    f.service.append_event(&mut s, different).await.unwrap();
    assert_eq!(get(&f, &s.key()).await.events.len(), 2);
}

async fn append_to_missing_session_fails(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    f.service.delete_session(s.key()).await.unwrap();
    let err = f
        .service
        .append_event(&mut s, event(&f, "agent"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::SessionNotFound { .. }), "{err}");
}

async fn later_values_overwrite_earlier_ones(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    for i in 0..3 {
        f.service
            .append_event(
                &mut s,
                event(&f, "agent")
                    .with_state("n", i)
                    .with_state("user:n", i),
            )
            .await
            .unwrap();
    }
    let fresh = get(&f, &s.key()).await;
    assert_eq!(fresh.state["n"], 2);
    assert_eq!(fresh.state["user:n"], 2);
}

async fn events_round_trip_exactly(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    let call = FunctionCall::new(
        "f",
        json!({"x": [1, 2.5, null]}).as_object().cloned().unwrap(),
    )
    .with_id("c1");
    let e = event(&f, "agent")
        .with_content(Content::new(
            Role::Model,
            [
                Part::text("hi"),
                Part::inline_data("image/png", vec![0, 1, 255]),
                Part::function_call(call),
            ],
        ))
        .with_state("nested", json!({"a": {"b": [true, "x"]}}));
    let stored = f.service.append_event(&mut s, e).await.unwrap();
    assert_eq!(get(&f, &s.key()).await.events, vec![stored]);
}

// ---- get / list / delete ----------------------------------------------------

async fn get_missing_returns_none(f: Fixture) {
    let r = f
        .service
        .get_session(GetSessionRequest::new(SessionKey::new(
            f.app("app"),
            "u",
            "nope",
        )))
        .await
        .unwrap();
    assert!(r.is_none());
}

async fn get_filters_events(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    for _ in 0..5 {
        f.clock.advance(10.0);
        f.service
            .append_event(&mut s, event(&f, "agent"))
            .await
            .unwrap();
    }
    // Events are at t = 1010, 1020, 1030, 1040, 1050.
    let key = s.key();
    let last2 = f
        .service
        .get_session(GetSessionRequest::new(key.clone()).num_recent_events(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        last2
            .events
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        ["event-4", "event-5"]
    );

    let none = f
        .service
        .get_session(GetSessionRequest::new(key.clone()).num_recent_events(0))
        .await
        .unwrap()
        .unwrap();
    assert!(none.events.is_empty());

    let after = f
        .service
        .get_session(GetSessionRequest::new(key.clone()).after(Timestamp::from_secs_f64(1030.0)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.events.len(), 3, "after is inclusive");

    let both = f
        .service
        .get_session(
            GetSessionRequest::new(key)
                .after(Timestamp::from_secs_f64(1030.0))
                .num_recent_events(1),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(both.events[0].id, "event-5");
}

async fn returned_sessions_are_copies(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    s.state.insert("local".into(), json!(1));
    s.events.push(event(&f, "x"));
    let fresh = get(&f, &s.key()).await;
    assert!(fresh.state.is_empty());
    assert!(fresh.events.is_empty());
}

async fn list_sessions_by_user_and_app_without_events(f: Fixture) {
    let mut a = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1").with_session_id("b"),
    )
    .await;
    for (app, user, id) in [
        (f.app("app"), "u1", "a"),
        (f.app("app"), "u2", "c"),
        (f.app("other"), "u1", "d"),
    ] {
        create(&f, CreateSessionRequest::new(app, user).with_session_id(id)).await;
    }
    f.service
        .append_event(&mut a, event(&f, "agent").with_state("k", "v"))
        .await
        .unwrap();

    let u1 = f
        .service
        .list_sessions(ListSessionsRequest::for_user(f.app("app"), "u1"))
        .await
        .unwrap();
    assert_eq!(
        u1.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(u1.iter().all(|s| s.events.is_empty()));
    assert_eq!(u1[1].state["k"], "v");

    let all = f
        .service
        .list_sessions(ListSessionsRequest::for_app(f.app("app")))
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
}

async fn delete_is_idempotent(f: Fixture) {
    let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
    f.service
        .append_event(&mut s, event(&f, "agent").with_state("k", 1))
        .await
        .unwrap();
    f.service.delete_session(s.key()).await.unwrap();
    f.service.delete_session(s.key()).await.unwrap();
    assert!(
        f.service
            .get_session(GetSessionRequest::new(s.key()))
            .await
            .unwrap()
            .is_none()
    );
    // A new session with the same id starts empty.
    let again = create(
        &f,
        CreateSessionRequest::new(f.app("app"), "u1").with_session_id(s.id.clone()),
    )
    .await;
    assert!(get(&f, &again.key()).await.events.is_empty());
    assert!(again.state.is_empty());
}

async fn concurrent_appends_keep_every_shared_key(f: Fixture) {
    let mut handles = Vec::new();
    let app = f.app("app");
    for i in 0..8 {
        let service = f.service.clone();
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let mut s = service
                .create_session(CreateSessionRequest::new(app, format!("u{i}")))
                .await
                .unwrap();
            let e =
                Event::new(&Platform::system(), "inv", "agent").with_state(format!("app:k{i}"), i);
            service.append_event(&mut s, e).await.unwrap();
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let all = f
        .service
        .list_sessions(ListSessionsRequest::for_app(app))
        .await
        .unwrap();
    assert_eq!(all.len(), 8);
    for i in 0..8 {
        assert_eq!(all[0].state[&format!("app:k{i}")], i, "no update was lost");
    }
}

macro_rules! suite {
    ($backend:ident => $make:expr; $($check:ident),* $(,)?) => {
        mod $backend {
            use super::*;
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
                async fn $check() {
                    if let Some(f) = $make.await {
                        super::$check(f).await;
                    }
                }
            )*
        }
    };
}

macro_rules! all_checks {
    ($backend:ident => $make:expr) => {
        suite!($backend => $make;
            create_generates_id_and_timestamp,
            create_uses_trimmed_given_id_and_rejects_duplicates,
            blank_session_id_is_generated,
            create_rejects_empty_names,
            initial_state_is_split_by_scope,
            append_persists_event_and_scoped_state,
            partial_events_are_not_stored,
            equal_redelivery_is_idempotent,
            append_to_missing_session_fails,
            later_values_overwrite_earlier_ones,
            events_round_trip_exactly,
            get_missing_returns_none,
            get_filters_events,
            returned_sessions_are_copies,
            list_sessions_by_user_and_app_without_events,
            delete_is_idempotent,
            concurrent_appends_keep_every_shared_key,
        );
    };
}

all_checks!(memory => in_memory());
#[cfg(feature = "sqlite")]
all_checks!(sqlite_backend => sqlite());
#[cfg(feature = "postgres")]
all_checks!(postgres_backend => postgres());

// ---- property: stored state equals a model of the scope rules ----------------

fn key_strategy() -> impl Strategy<Value = String> {
    (prop_oneof!["", "app:", "user:", "temp:"], "[a-c]").prop_map(|(p, k)| format!("{p}{k}"))
}

proptest! {
    #[test]
    fn stored_state_matches_scope_model(
        deltas in prop::collection::vec(
            prop::collection::btree_map(key_strategy(), 0i64..5, 0..4),
            0..6,
        )
    ) {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let f = in_memory().await.unwrap();
            let mut s = create(&f, CreateSessionRequest::new(f.app("app"), "u1")).await;
            let mut model: BTreeMap<String, Value> = BTreeMap::new();
            for delta in &deltas {
                let mut e = event(&f, "agent");
                for (k, v) in delta {
                    e = e.with_state(k.clone(), *v);
                    if StateScope::of(k).0 != StateScope::Temp {
                        model.insert(k.clone(), json!(v));
                    }
                }
                f.service.append_event(&mut s, e).await.unwrap();
            }
            let fresh = get(&f, &s.key()).await;
            prop_assert_eq!(&fresh.state, &model);
            // The caller's copy has the same state plus any temp: keys.
            let without_temp: BTreeMap<_, _> = s
                .state
                .iter()
                .filter(|(k, _)| StateScope::of(k).0 != StateScope::Temp)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            prop_assert_eq!(without_temp, model);
            Ok(())
        })?;
    }
}
