//! Sliding-window compaction through the runner.
#![cfg(feature = "testing")]

use adkit::compaction::{CompactionConfig, LlmEventSummarizer};
use adkit::prelude::*;
use adkit::testing::MockModel;

fn runner(
    agent_model: &MockModel,
    summarizer: &MockModel,
    interval: usize,
    overlap: usize,
) -> Runner {
    let agent = LlmAgent::builder("assistant")
        .model(agent_model.clone())
        .build()
        .unwrap();
    Runner::builder("app", agent)
        .auto_create_session(true)
        .compaction(
            CompactionConfig::new(
                interval,
                overlap,
                LlmEventSummarizer::new(summarizer.clone()),
            )
            .unwrap(),
        )
        .build()
        .unwrap()
}

async fn session(r: &Runner) -> Session {
    r.session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn summary_replaces_old_turns_in_the_next_request() {
    let model = MockModel::new("agent")
        .reply_text("r1")
        .reply_text("r2")
        .reply_text("r3");
    let summarizer = MockModel::new("summarizer").reply_text("The user asked q1 and q2.");
    let r = runner(&model, &summarizer, 2, 0);

    r.ask("u", "s", "q1").await.unwrap();
    assert!(summarizer.requests().is_empty(), "one turn is not enough");
    r.ask("u", "s", "q2").await.unwrap();

    // The summarizer saw both turns in ADK's prompt format.
    let prompt = summarizer.requests()[0].contents[0].text();
    assert!(
        prompt.contains("user: q1\nassistant: r1\nuser: q2\nassistant: r2"),
        "{prompt}"
    );

    // A summary event was stored after the turn, covering both turns.
    let s = session(&r).await;
    let last = s.events.last().unwrap();
    let compaction = last.actions.compaction.as_ref().expect("summary event");
    assert_eq!(last.author, "user");
    assert!(last.content.is_none());
    assert_eq!(
        compaction.compacted_content.text(),
        "The user asked q1 and q2."
    );
    assert_eq!(compaction.start_timestamp, s.events[0].timestamp);
    assert_eq!(s.events.len(), 5, "raw events are kept");

    // The next request sends the summary instead of the old turns.
    r.ask("u", "s", "q3").await.unwrap();
    let history: Vec<(Option<Role>, String)> = model.requests()[2]
        .contents
        .iter()
        .map(|c| (c.role, c.text()))
        .collect();
    assert_eq!(
        history,
        [
            (Some(Role::Model), "The user asked q1 and q2.".to_owned()),
            (Some(Role::User), "q3".to_owned()),
        ]
    );
}

#[tokio::test]
async fn summarizer_failure_does_not_fail_the_turn() {
    let model = MockModel::new("agent").reply_text("r1");
    let summarizer = MockModel::new("summarizer").reply_error(Error::other("quota"));
    let r = runner(&model, &summarizer, 1, 0);
    assert_eq!(r.ask("u", "s", "q1").await.unwrap(), "r1");
    let s = session(&r).await;
    assert!(s.events.iter().all(|e| e.actions.compaction.is_none()));
    assert_eq!(summarizer.requests().len(), 1);
}

#[test]
fn zero_interval_is_rejected() {
    let summarizer = LlmEventSummarizer::new(MockModel::new("m"));
    assert!(CompactionConfig::new(0, 0, summarizer.clone()).is_err());
    assert!(summarizer.with_prompt_template("no placeholder").is_err());
}
