//! Calls the real provider APIs, with real credentials. Nothing here is
//! mocked; the mock suites are in `providers.rs` and the other test files.
//!
//! Every test is ignored by default, because it needs a key, costs a little
//! and depends on a service. Name the provider to run its tests:
//!
//! ```sh
//! GEMINI_API_KEY=...    cargo test --test live gemini:: -- --ignored
//! OPENAI_API_KEY=...    cargo test --test live --features openai openai -- --ignored
//! ANTHROPIC_API_KEY=... cargo test --test live --features anthropic claude -- --ignored
//! ```
//!
//! `openai` matches two modules: `openai_responses` and `openai_chat`. The
//! `vertex` module needs Google credentials, `GOOGLE_CLOUD_PROJECT` and the
//! `vertex` feature. `ADKIT_LIVE_GEMINI_MODEL`, `ADKIT_LIVE_OPENAI_MODEL` and
//! `ADKIT_LIVE_CLAUDE_MODEL` choose other models.
//!
//! A missing key fails the tests: a run that verified nothing must not pass.
//! The `rejects_a_bad_key` tests need no key.
#![cfg(any(feature = "gemini", feature = "openai", feature = "anthropic"))]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use adkit::agent::{RunConfig, StreamingMode};
use adkit::model::{GenerateConfig, ThinkingConfig};
use adkit::prelude::*;
use futures::StreamExt;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// The settings the suite runs with. Reasoning is kept short, and its
/// summaries are asked for where the provider has them.
fn settings(level: &str, include_thoughts: bool) -> GenerateConfig {
    let mut thinking = ThinkingConfig::default();
    thinking.thinking_level = Some(level.into());
    thinking.include_thoughts = include_thoughts.then_some(true);
    let mut config = GenerateConfig::default();
    config.thinking_config = Some(thinking);
    config
}

async fn generates_text(model: impl Model, config: GenerateConfig) {
    let request = LlmRequest::new([Content::user("Reply with exactly the word: pong")])
        .with_system_instruction("Follow the instructions literally.")
        .with_config(config);
    let whole: Vec<_> = model.generate(request.clone()).collect().await;
    assert_eq!(whole.len(), 1);
    let reply = whole[0].as_ref().expect("a reply");
    assert!(
        reply.text_content().to_lowercase().contains("pong"),
        "{reply:?}"
    );
    assert!(
        reply.finish_reason.as_ref().is_some_and(|r| r.is_stop()),
        "{reply:?}"
    );
    let usage = reply.usage_metadata.as_ref().expect("token counts");
    assert!(usage.prompt_token_count > Some(0) && usage.total_token_count > Some(0));

    let mut fragments = String::new();
    let mut last = None;
    let mut stream = model.generate(request.with_stream(true));
    while let Some(reply) = stream.next().await {
        let reply = reply.expect("a streamed reply");
        if reply.partial {
            fragments.push_str(&reply.text_content());
        } else {
            last = Some(reply);
        }
    }
    let last = last.expect("a final reply");
    assert!(
        last.text_content().to_lowercase().contains("pong"),
        "{last:?}"
    );
    assert_eq!(fragments, last.text_content(), "the fragments add up");
}

#[derive(Deserialize, JsonSchema)]
struct City {
    /// The city's name in English.
    city: String,
}

/// An agent calls a tool for two cities, reads the results, and is asked
/// about them again in the next turn, without tools' help.
async fn runs_tools_over_turns(model: impl Model, config: GenerateConfig, streaming: bool) {
    let called = Arc::new(Mutex::new(BTreeSet::new()));
    let log = called.clone();
    let weather = FunctionTool::new(
        "get_temperature",
        "The current temperature in a city, in degrees Celsius.",
        move |args: City, _ctx| {
            let log = log.clone();
            async move {
                let celsius = if args.city.contains("Oslo") { 17 } else { 31 };
                log.lock().unwrap().insert(args.city);
                Ok(json!({"celsius": celsius}))
            }
        },
    )
    .unwrap();
    let agent = LlmAgent::builder("weather")
        .model(model)
        .instruction(
            "Use get_temperature for every city the user names, all in one step when you can. \
             Always include the exact numbers in your answer.",
        )
        .tool(weather)
        .generate_config(config)
        .build()
        .unwrap();
    let runner = Runner::builder("live", agent)
        .auto_create_session(true)
        .build()
        .unwrap();
    let mut run = RunConfig::default();
    if streaming {
        run.streaming_mode = StreamingMode::Sse;
    }
    let ask = async |question: &str| {
        let mut events =
            runner.run_with_config("user", "session", Content::user(question), run.clone());
        let mut answer = String::new();
        let mut fragments = 0;
        while let Some(event) = events.next().await {
            let event = event.expect("the turn succeeds");
            assert_eq!(event.error_code, None, "{event:?}");
            fragments += usize::from(event.partial);
            if event.is_final_response() {
                answer = event
                    .content
                    .as_ref()
                    .map(Content::text)
                    .unwrap_or_default();
            }
        }
        assert_eq!(fragments > 0, streaming);
        answer
    };

    let answer = ask("How warm is it in Oslo and in Cairo right now?").await;
    assert!(answer.contains("17") && answer.contains("31"), "{answer}");
    assert_eq!(called.lock().unwrap().len(), 2, "one call for each city");

    let answer =
        ask("Without calling a tool: which of those two was colder, and how warm was it?").await;
    assert!(answer.contains("Oslo") && answer.contains("17"), "{answer}");
}

#[derive(Deserialize, JsonSchema)]
#[allow(dead_code)]
struct Person {
    name: String,
    age: u32,
    /// Leave out if the text does not say.
    city: Option<String>,
}

async fn answers_in_a_schema(model: impl Model, mut config: GenerateConfig) {
    config.response_mime_type = Some("application/json".into());
    config.response_json_schema = Some(schemars::schema_for!(Person).to_value());
    let request = LlmRequest::new([Content::user(
        "Extract the person as JSON: Ada Lovelace was 36 years old.",
    )])
    .with_config(config);
    let reply = model
        .generate(request)
        .next()
        .await
        .unwrap()
        .expect("a reply");
    let person: Person = serde_json::from_str(&reply.text_content())
        .unwrap_or_else(|e| panic!("{e}: {}", reply.text_content()));
    assert!(person.name.contains("Ada"));
    assert_eq!(person.age, 36);
}

/// The provider itself refuses the key, and the error says so.
async fn rejects(model: impl Model) {
    let request = LlmRequest::new([Content::user("hi")]);
    let error = model.generate(request).next().await.unwrap().unwrap_err();
    match &error {
        Error::Api {
            status, message, ..
        } => {
            assert!(matches!(status, 400 | 401 | 403), "{error}");
            assert!(!message.is_empty());
        }
        _ => panic!("{error:?}"),
    }
    assert!(!error.is_transient());
}

/// The suite, for one provider: how to make its model, a model with a key it
/// must refuse, and the settings to use.
macro_rules! live {
    ($name:ident, $feature:literal, $model:expr, $bad:expr, $config:expr) => {
        #[cfg(feature = $feature)]
        mod $name {
            use super::*;

            #[tokio::test]
            #[ignore = "calls a real API"]
            async fn rejects_a_bad_key() {
                rejects($bad).await;
            }

            #[tokio::test]
            #[ignore = "calls a real API"]
            async fn generates_text() {
                super::generates_text($model, $config).await;
            }

            #[tokio::test]
            #[ignore = "calls a real API"]
            async fn runs_tools_over_turns() {
                super::runs_tools_over_turns($model, $config, false).await;
            }

            #[tokio::test]
            #[ignore = "calls a real API"]
            async fn runs_tools_over_turns_streaming() {
                super::runs_tools_over_turns($model, $config, true).await;
            }

            #[tokio::test]
            #[ignore = "calls a real API"]
            async fn answers_in_a_schema() {
                super::answers_in_a_schema($model, $config).await;
            }
        }
    };
}

fn gemini_model() -> String {
    env_or("ADKIT_LIVE_GEMINI_MODEL", "gemini-3.8-flash")
}

live!(
    gemini,
    "gemini",
    adkit::model::Gemini::from_env(gemini_model()).expect("GEMINI_API_KEY is set"),
    adkit::model::Gemini::new(gemini_model(), "not-a-key").unwrap(),
    settings("LOW", true)
);

live!(
    vertex,
    "vertex",
    adkit::model::Gemini::vertex_from_env(
        gemini_model(),
        std::env::var("GOOGLE_CLOUD_PROJECT").expect("GOOGLE_CLOUD_PROJECT is set"),
        env_or("GOOGLE_CLOUD_LOCATION", "global"),
    )
    .expect("Google credentials"),
    adkit::model::Gemini::builder(gemini_model())
        .vertex("no-such-project", "global")
        .access_token_source(adkit::model::StaticToken::new("not-a-token"))
        .build()
        .unwrap(),
    settings("LOW", true)
);

#[cfg(feature = "openai")]
fn openai(key: Option<&str>) -> adkit::model::openai::OpenAiBuilder {
    // Always OpenAI itself, whatever OPENAI_BASE_URL says.
    let key = key.map_or_else(
        || std::env::var("OPENAI_API_KEY").expect("OPENAI_API_KEY is set"),
        Into::into,
    );
    adkit::model::openai::OpenAi::builder(env_or("ADKIT_LIVE_OPENAI_MODEL", "gpt-6-luna"))
        .api_key(key)
}

live!(
    openai_responses,
    "openai",
    openai(None).build_responses().unwrap(),
    openai(Some("sk-not-a-key")).build_responses().unwrap(),
    settings("low", true)
);

live!(
    openai_chat,
    "openai",
    openai(None).build().unwrap(),
    openai(Some("sk-not-a-key")).build().unwrap(),
    // OpenAI's reasoning models take tools on this API only without reasoning.
    settings("none", false)
);

#[cfg(feature = "anthropic")]
fn claude(key: Option<&str>) -> adkit::model::anthropic::Claude {
    // Only an API key counts, and only the Claude API itself: not a sign-in or
    // a proxy that happens to be configured on this machine.
    let key = key.map_or_else(
        || std::env::var("ANTHROPIC_API_KEY").expect("ANTHROPIC_API_KEY is set"),
        Into::into,
    );
    let client = anthropic::Client::builder()
        .api_key(key)
        .base_url("https://api.anthropic.com")
        .build()
        .unwrap();
    let model = env_or("ADKIT_LIVE_CLAUDE_MODEL", "claude-opus-5-5");
    adkit::model::anthropic::Claude::new(model, client).unwrap()
}

live!(
    claude_api,
    "anthropic",
    claude(None),
    claude(Some("sk-ant-not-a-key")),
    settings("low", true)
);
