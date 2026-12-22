//! Calls the real Gemini API. Ignored by default; run with
//! `GEMINI_API_KEY=... cargo test --test gemini_live -- --ignored`.
//! Override the model with `ADKIT_LIVE_MODEL`.
#![cfg(feature = "gemini")]

use adkit::model::{FunctionDeclaration, Gemini, LlmRequest, Model};
use adkit::types::Content;
use futures::StreamExt;
use serde_json::json;

fn model() -> Gemini {
    let name = std::env::var("ADKIT_LIVE_MODEL").unwrap_or_else(|_| "gemini-3.8-flash".into());
    Gemini::from_env(name).expect("set GOOGLE_API_KEY or GEMINI_API_KEY")
}

#[tokio::test]
#[ignore = "calls the real Gemini API"]
async fn live_text_non_streaming_and_streaming() {
    let model = model();
    let req = LlmRequest::new([Content::user("Reply with exactly the word: pong")]);
    let out: Vec<_> = model.generate(req.clone()).collect().await;
    assert_eq!(out.len(), 1);
    let r = out[0].as_ref().unwrap();
    assert!(r.text_content().to_lowercase().contains("pong"), "{r:?}");

    let out: Vec<_> = model.generate(req.with_stream(true)).collect().await;
    let last = out.last().unwrap().as_ref().unwrap();
    assert!(!last.partial);
    assert!(
        last.text_content().to_lowercase().contains("pong"),
        "{last:?}"
    );
}

#[tokio::test]
#[ignore = "calls the real Gemini API"]
async fn live_function_call() {
    let req = LlmRequest::new([Content::user("What is the weather in Paris? Use the tool.")])
        .with_tool(
            FunctionDeclaration::new("get_weather", "Returns the current weather for a city.")
                .with_parameters(json!({
                    "type": "object",
                    "properties": {"city": {"type": "string"}},
                    "required": ["city"]
                })),
        );
    let out: Vec<_> = model().generate(req).collect().await;
    let r = out[0].as_ref().unwrap();
    let call = r
        .content
        .as_ref()
        .unwrap()
        .function_calls()
        .next()
        .expect("a function call");
    assert_eq!(call.name, "get_weather");
    assert!(call.args["city"].as_str().unwrap().contains("Paris"));
}
