//! Behavior every `SessionService` must have. Each check is written against
//! `&dyn SessionService` so later implementations (e.g. SQL) reuse it.

use std::collections::BTreeMap;
use std::sync::Arc;

use adkit::platform::{ManualClock, SequentialIds};
use adkit::prelude::*;
use adkit::session::StateScope;
use proptest::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    service: Box<dyn SessionService>,
    clock: Arc<ManualClock>,
    events: Platform,
}

fn in_memory() -> Fixture {
    let clock = Arc::new(ManualClock::new(Timestamp::from_secs_f64(1000.0)));
    let service = InMemorySessionService::with_platform(Platform::from_arcs(
        clock.clone(),
        Arc::new(SequentialIds::new("session")),
    ));
    Fixture {
        service: Box::new(service),
        events: Platform::from_arcs(clock.clone(), Arc::new(SequentialIds::new("event"))),
        clock,
    }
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

// ---- create -----------------------------------------------------------------

#[tokio::test]
async fn create_generates_id_and_timestamp() {
    let f = in_memory();
    let s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    assert_eq!(s.id, "session-1");
    assert_eq!(s.app_name, "app");
    assert_eq!(s.user_id, "u1");
    assert_eq!(s.last_update_time.as_secs_f64(), 1000.0);
    assert!(s.events.is_empty());
}

#[tokio::test]
async fn create_uses_trimmed_given_id_and_rejects_duplicates() {
    let f = in_memory();
    let s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("  s1 "))
        .await
        .unwrap();
    assert_eq!(s.id, "s1");
    let err = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("s1"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::SessionAlreadyExists { .. }), "{err}");

    // Same id for a different user or app is fine.
    for (app, user) in [("app", "u2"), ("other", "u1")] {
        f.service
            .create_session(CreateSessionRequest::new(app, user).with_session_id("s1"))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn blank_session_id_is_generated() {
    let f = in_memory();
    let s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("   "))
        .await
        .unwrap();
    assert_eq!(s.id, "session-1");
}

#[tokio::test]
async fn create_rejects_empty_names() {
    let f = in_memory();
    for (app, user) in [("", "u"), ("a", ""), ("  ", "u")] {
        let err = f
            .service
            .create_session(CreateSessionRequest::new(app, user))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)), "{err}");
    }
}

#[tokio::test]
async fn initial_state_is_split_by_scope() {
    let f = in_memory();
    let s = f
        .service
        .create_session(
            CreateSessionRequest::new("app", "u1")
                .with_session_id("s1")
                .with_state("topic", "rust")
                .with_state("user:name", "Ada")
                .with_state("app:version", 3)
                .with_state("temp:scratch", true),
        )
        .await
        .unwrap();
    assert_eq!(s.state["topic"], "rust");
    assert_eq!(s.state["user:name"], "Ada");
    assert_eq!(s.state["app:version"], 3);
    assert!(
        !s.state.contains_key("temp:scratch"),
        "temp state is never stored"
    );

    // A second session of the same user sees user: and app: but not topic.
    let s2 = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    assert_eq!(s2.state.get("user:name"), Some(&json!("Ada")));
    assert_eq!(s2.state.get("app:version"), Some(&json!(3)));
    assert_eq!(s2.state.get("topic"), None);

    // Another user sees only app:.
    let s3 = f
        .service
        .create_session(CreateSessionRequest::new("app", "u2"))
        .await
        .unwrap();
    assert_eq!(s3.state.get("app:version"), Some(&json!(3)));
    assert_eq!(s3.state.get("user:name"), None);

    // Another app sees nothing.
    let s4 = f
        .service
        .create_session(CreateSessionRequest::new("other", "u1"))
        .await
        .unwrap();
    assert!(s4.state.is_empty());
}

// ---- append -----------------------------------------------------------------

#[tokio::test]
async fn append_persists_event_and_scoped_state() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("s1"))
        .await
        .unwrap();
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
    let other_session = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    assert_eq!(other_session.state["user:pref"], "dark");
    assert_eq!(other_session.state.get("count"), None);
    let other_user = f
        .service
        .create_session(CreateSessionRequest::new("app", "u2"))
        .await
        .unwrap();
    assert_eq!(other_user.state["app:hits"], 10);
    assert_eq!(other_user.state.get("user:pref"), None);
}

#[tokio::test]
async fn partial_events_are_not_stored() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    let e = event(&f, "agent").with_partial(true).with_state("k", 1);
    let out = f.service.append_event(&mut s, e.clone()).await.unwrap();
    assert_eq!(out, e);
    assert!(s.events.is_empty());
    let fresh = get(&f, &s.key()).await;
    assert!(fresh.events.is_empty());
    assert!(fresh.state.is_empty());
}

#[tokio::test]
async fn equal_redelivery_is_idempotent() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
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

#[tokio::test]
async fn append_to_missing_session_fails() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    f.service.delete_session(s.key()).await.unwrap();
    let err = f
        .service
        .append_event(&mut s, event(&f, "agent"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::SessionNotFound { .. }), "{err}");
}

#[tokio::test]
async fn later_values_overwrite_earlier_ones() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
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

// ---- get / list / delete ----------------------------------------------------

#[tokio::test]
async fn get_missing_returns_none() {
    let f = in_memory();
    let r = f
        .service
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "nope")))
        .await
        .unwrap();
    assert!(r.is_none());
}

#[tokio::test]
async fn get_filters_events() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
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

#[tokio::test]
async fn returned_sessions_are_copies() {
    let f = in_memory();
    let mut s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
        .await
        .unwrap();
    s.state.insert("local".into(), json!(1));
    s.events.push(event(&f, "x"));
    let fresh = get(&f, &s.key()).await;
    assert!(fresh.state.is_empty());
    assert!(fresh.events.is_empty());
}

#[tokio::test]
async fn list_sessions_by_user_and_app_without_events() {
    let f = in_memory();
    let mut a = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("b"))
        .await
        .unwrap();
    f.service
        .create_session(CreateSessionRequest::new("app", "u1").with_session_id("a"))
        .await
        .unwrap();
    f.service
        .create_session(CreateSessionRequest::new("app", "u2").with_session_id("c"))
        .await
        .unwrap();
    f.service
        .create_session(CreateSessionRequest::new("other", "u1").with_session_id("d"))
        .await
        .unwrap();
    f.service
        .append_event(&mut a, event(&f, "agent").with_state("k", "v"))
        .await
        .unwrap();

    let u1 = f
        .service
        .list_sessions(ListSessionsRequest::for_user("app", "u1"))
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
        .list_sessions(ListSessionsRequest::for_app("app"))
        .await
        .unwrap();
    assert_eq!(all.len(), 3);
}

#[tokio::test]
async fn delete_is_idempotent() {
    let f = in_memory();
    let s = f
        .service
        .create_session(CreateSessionRequest::new("app", "u1"))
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
}

#[tokio::test]
async fn usable_as_shared_trait_object() {
    let service: Arc<dyn SessionService> = Arc::new(InMemorySessionService::new());
    let mut handles = Vec::new();
    for i in 0..8 {
        let service = service.clone();
        handles.push(tokio::spawn(async move {
            let mut s = service
                .create_session(CreateSessionRequest::new("app", format!("u{i}")))
                .await
                .unwrap();
            let e = Event::new(&Platform::system(), "inv", "agent").with_state("app:last", i);
            service.append_event(&mut s, e).await.unwrap();
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let all = service
        .list_sessions(ListSessionsRequest::for_app("app"))
        .await
        .unwrap();
    assert_eq!(all.len(), 8);
    assert!(all[0].state["app:last"].is_number());
}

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
            let f = in_memory();
            let mut s = f.service.create_session(CreateSessionRequest::new("app", "u1")).await.unwrap();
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
