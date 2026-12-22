use super::*;
use crate::model::{FunctionDeclaration, GenerateConfig, ThinkingConfig};
use crate::types::{FileData, FunctionResponse};

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn wire(v: Value) -> WireResponse {
    serde_json::from_value(v).unwrap()
}

/// A turn as OpenAI returns it: reasoning, a progress note and two calls.
fn tool_turn() -> Value {
    json!({
        "id": "resp_1", "status": "completed", "model": "gpt-x-1", "error": null,
        "incomplete_details": null,
        "output": [
            {"type": "reasoning", "id": "rs_1", "encrypted_content": "gAAA",
             "summary": [{"type": "summary_text", "text": "Two cities."},
                         {"type": "summary_text", "text": "Two calls."}]},
            {"type": "message", "id": "msg_1", "status": "completed", "role": "assistant",
             "phase": "commentary",
             "content": [{"type": "output_text", "text": "Checking both.", "annotations": [], "logprobs": []}]},
            {"type": "function_call", "id": "fc_1", "call_id": "call_1", "status": "completed",
             "name": "get_weather", "arguments": "{\"city\":\"Oslo\"}"},
            {"type": "function_call", "id": "fc_2", "call_id": "call_2", "status": "completed",
             "name": "get_weather", "arguments": "{\"city\":\"Rome\"}"}
        ],
        "usage": {"input_tokens": 75, "input_tokens_details": {"cached_tokens": 64, "cache_write_tokens": 0},
                  "output_tokens": 50, "output_tokens_details": {"reasoning_tokens": 30}, "total_tokens": 125}
    })
}

#[test]
fn a_turn_is_mapped_and_sent_back_item_by_item() {
    let reply = convert(wire(tool_turn())).unwrap();
    let content = reply.content.unwrap();
    assert_eq!(content.parts.len(), 4);
    assert_eq!(
        content.parts[0].as_text(),
        Some("Two cities.\n\nTwo calls.")
    );
    assert!(content.parts[0].thought && content.parts[1].thought);
    assert_eq!(content.text(), "", "commentary is not the answer");
    let ids: Vec<_> = content
        .function_calls()
        .map(|c| c.id.clone().unwrap())
        .collect();
    assert_eq!(ids, ["call_1", "call_2"]);
    let usage = reply.usage_metadata.unwrap();
    assert_eq!(usage.prompt_token_count, Some(75));
    assert_eq!(usage.cached_content_token_count, Some(64));
    assert_eq!(usage.candidates_token_count, Some(20));
    assert_eq!(usage.thoughts_token_count, Some(30));
    assert_eq!(usage.total_token_count, Some(125));

    // Sessions store contents as JSON: the state must survive it.
    let content: Content = serde_json::from_value(serde_json::to_value(content).unwrap()).unwrap();
    let answer = |id: &str, t: i32| {
        Part::function_response(
            FunctionResponse::new("get_weather", obj(json!({"t": t}))).with_id(id),
        )
    };
    let req = LlmRequest::new([
        Content::user("Oslo and Rome?"),
        content,
        Content::new(Role::User, [answer("call_1", 3), answer("call_2", 20)]),
    ]);
    let body = request_body("gpt-x", &req).unwrap();
    assert_eq!(
        body,
        json!({
            "model": "gpt-x",
            "store": false,
            "input": [
                {"role": "user", "content": [{"type": "input_text", "text": "Oslo and Rome?"}]},
                {"type": "reasoning", "id": "rs_1", "encrypted_content": "gAAA",
                 "summary": [{"type": "summary_text", "text": "Two cities."},
                             {"type": "summary_text", "text": "Two calls."}]},
                {"type": "message", "id": "msg_1", "status": "completed", "role": "assistant",
                 "phase": "commentary",
                 "content": [{"type": "output_text", "text": "Checking both.", "annotations": []}]},
                {"type": "function_call", "id": "fc_1", "call_id": "call_1", "status": "completed",
                 "name": "get_weather", "arguments": "{\"city\":\"Oslo\"}"},
                {"type": "function_call", "id": "fc_2", "call_id": "call_2", "status": "completed",
                 "name": "get_weather", "arguments": "{\"city\":\"Rome\"}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "{\"t\":3}"},
                {"type": "function_call_output", "call_id": "call_2", "output": "{\"t\":20}"}
            ]
        })
    );
}

#[test]
fn history_from_other_models_and_cut_turns_are_valid_input() {
    let mut foreign = Part::text("someone else's reasoning");
    foreign.thought = true;
    foreign.thought_signature = Some(b"claude-signature".to_vec());
    let mut call = Part::function_call(FunctionCall::new("f", Map::new()));
    call.thought_signature = Some(vec![1, 2, 3]);
    let mut reasoning = Part::text("");
    reasoning.thought = true;
    reasoning.thought_signature = store(json!({"type": "reasoning", "id": "rs_1", "summary": []}));
    let req = LlmRequest::new([
        Content::new(Role::Model, [foreign, Part::text("hello"), call]),
        // The call this reasoning led to was left out.
        Content::new(Role::Model, [reasoning]),
    ]);
    assert_eq!(
        request_body("m", &req).unwrap()["input"],
        json!([
            {"role": "assistant", "content": "hello"},
            {"type": "function_call", "call_id": "f", "name": "f", "arguments": "{}"}
        ])
    );
}

#[test]
fn settings_are_mapped() {
    #[derive(schemars::JsonSchema)]
    #[allow(dead_code)]
    struct Verdict {
        score: u32,
        note: Option<String>,
    }
    let mut req = LlmRequest::new([Content::user("hi")])
        .with_system_instruction("be brief")
        .with_stream(true)
        .with_tool(FunctionDeclaration::new("now", "The time"))
        .with_config(GenerateConfig::default().max_output_tokens(64));
    req.config.top_p = Some(0.5);
    req.config.response_json_schema = Some(schemars::schema_for!(Verdict).to_value());
    req.config.thinking_config = Some(ThinkingConfig {
        include_thoughts: Some(true),
        thinking_level: Some("HIGH".into()),
        ..Default::default()
    });
    req.extra_body
        .insert("parallel_tool_calls".into(), json!(false));
    let body = request_body("m", &req).unwrap();
    assert_eq!(body["instructions"], "be brief");
    assert_eq!(
        body["reasoning"],
        json!({"effort": "high", "summary": "auto"})
    );
    assert_eq!(body["max_output_tokens"], 64);
    assert_eq!(body["top_p"], 0.5);
    assert_eq!(body["stream"], true);
    assert_eq!(body["parallel_tool_calls"], false);
    assert_eq!(
        body["tools"],
        json!([{"type": "function", "name": "now", "description": "The time", "strict": true,
                "parameters": {"type": "object", "properties": {}, "required": [],
                               "additionalProperties": false}}])
    );
    // `note` is optional, which strict mode cannot say.
    assert_eq!(body["text"]["format"]["type"], "json_schema");
    assert_eq!(body["text"]["format"]["strict"], false);

    type Change = fn(&mut GenerateConfig);
    let refused: [Change; 4] = [
        |c| c.top_k = Some(4),
        |c| c.seed = Some(1),
        |c| c.stop_sequences = vec!["END".into()],
        |c| {
            c.thinking_config = Some(ThinkingConfig {
                thinking_budget: Some(100),
                ..Default::default()
            })
        },
    ];
    for change in refused {
        let mut req = LlmRequest::new([Content::user("hi")]);
        change(&mut req.config);
        assert!(matches!(
            request_body("m", &req),
            Err(Error::InvalidArgument(_))
        ));
    }
}

#[test]
fn schemas_are_strict_only_when_their_meaning_is_kept() {
    #[derive(schemars::JsonSchema)]
    #[allow(dead_code)]
    enum Unit {
        Celsius,
        Kelvin,
    }
    /// A place.
    #[derive(schemars::JsonSchema)]
    #[allow(dead_code)]
    struct Place {
        /// Its name.
        name: String,
        height: u32,
        unit: Unit,
    }
    #[derive(schemars::JsonSchema)]
    #[allow(dead_code)]
    struct Trip {
        /// Where to.
        stops: Vec<Place>,
        first: Place,
    }
    let strict = strict_schema(&schemars::schema_for!(Trip).to_value()).unwrap();
    assert_eq!(strict["additionalProperties"], false);
    assert_eq!(
        strict["properties"]["first"],
        json!({"$ref": "#/$defs/Place"})
    );
    let place = &strict["$defs"]["Place"];
    assert_eq!(place["additionalProperties"], false);
    assert_eq!(place["properties"]["name"]["description"], "Its name.");
    assert_eq!(
        place["properties"]["height"],
        json!({"type": "integer", "minimum": 0})
    );

    let object = |p: Value| json!({"type": "object", "properties": {"a": p}, "required": ["a"]});
    assert!(strict_schema(&object(json!({"type": ["string", "null"]}))).is_some());
    for loose in [
        json!({"type": "object", "properties": {"a": {"type": "string"}}}),
        json!({"type": "object"}),
        json!({"anyOf": [object(json!({"type": "string"}))]}),
        json!(true),
        object(json!(true)),
        object(json!({"type": "string", "format": "uri"})),
        object(json!({"type": "string", "maxLength": 3})),
        object(json!({"type": "object", "additionalProperties": {"type": "string"}})),
        object(json!({"oneOf": [{"type": "string"}]})),
    ] {
        assert_eq!(strict_schema(&loose), None, "{loose}");
    }
}

#[test]
fn media_is_sent_inline_or_by_url() {
    let file = |uri: &str, mime: Option<&str>| {
        Part::new(PartData::FileData(FileData {
            file_uri: uri.into(),
            mime_type: mime.map(Into::into),
            display_name: None,
        }))
    };
    let body = |part: Part| {
        let req = LlmRequest::new([Content::new(Role::User, [part])]);
        request_body("m", &req).map(|b| b["input"][0]["content"][0].clone())
    };
    assert_eq!(
        body(Part::inline_data("image/png", vec![1, 2, 3])).unwrap(),
        json!({"type": "input_image", "image_url": "data:image/png;base64,AQID"})
    );
    assert_eq!(
        body(Part::inline_data("application/pdf", vec![1, 2, 3])).unwrap(),
        json!({"type": "input_file", "filename": "document.pdf",
               "file_data": "data:application/pdf;base64,AQID"})
    );
    assert_eq!(
        body(file("https://x.test/a.pdf", Some("application/pdf"))).unwrap(),
        json!({"type": "input_file", "file_url": "https://x.test/a.pdf"})
    );
    assert_eq!(
        body(file("https://x.test/a.png", None)).unwrap()["type"],
        "input_image"
    );
    assert!(body(Part::inline_data("audio/wav", vec![0])).is_err());
    assert!(body(Part::inline_data("application/zip", vec![0])).is_err());
}

#[test]
fn incomplete_refused_and_failed_responses() {
    let message = |content: Value| json!([{"type": "message", "id": "m", "content": [content]}]);
    let cut = |output: Value| {
        convert(wire(json!({
            "status": "incomplete", "output": output,
            "incomplete_details": {"reason": "max_output_tokens"}
        })))
        .unwrap()
    };
    let some = cut(message(json!({"type": "output_text", "text": "Once upon"})));
    assert_eq!(some.text_content(), "Once upon");
    assert_eq!(some.finish_reason.unwrap().as_str(), "MAX_TOKENS");
    assert_eq!(some.error_code, None);
    // Nothing but reasoning, or a call cut off in its arguments.
    for output in [
        json!([{"type": "reasoning", "id": "r", "summary": []}]),
        json!([{"type": "function_call", "call_id": "c", "name": "f", "arguments": "{\"a"}]),
    ] {
        assert_eq!(cut(output).error_code.as_deref(), Some("MAX_TOKENS"));
    }

    let refused = convert(wire(json!({
        "status": "completed",
        "output": message(json!({"type": "refusal", "refusal": "I can't help with that."}))
    })))
    .unwrap();
    assert_eq!(refused.error_code.as_deref(), Some("SAFETY"));
    assert_eq!(
        refused.error_message.as_deref(),
        Some("I can't help with that.")
    );

    let malformed = convert(wire(json!({
        "status": "completed",
        "output": [{"type": "function_call", "call_id": "c", "name": "f", "arguments": "[1]"}]
    })))
    .unwrap();
    assert_eq!(
        malformed.error_code.as_deref(),
        Some("MALFORMED_FUNCTION_CALL")
    );

    for (code, status, transient) in [
        ("server_error", 500, true),
        ("rate_limit_exceeded", 429, true),
        ("insufficient_quota", 429, false),
        ("invalid_prompt", 400, false),
    ] {
        let error = convert(wire(json!({
            "status": "failed", "output": [], "error": {"code": code, "message": "no"}
        })))
        .unwrap_err();
        assert_eq!(error.is_transient(), transient, "{code}");
        assert!(matches!(error, Error::Api { status: s, .. } if s == status));
    }
    assert!(convert(wire(json!({"status": "queued", "output": []}))).is_err());
}

#[test]
fn items_of_hosted_tools_are_kept() {
    let search = json!({"type": "web_search_call", "id": "ws_1", "status": "completed",
                        "action": {"type": "search", "query": "adk"}});
    let reply = convert(wire(json!({"status": "completed", "output": [
        search, {"type": "message", "id": "m", "status": "completed", "phase": "final_answer",
                 "content": [{"type": "output_text", "text": "Found it."}]}
    ]})))
    .unwrap();
    assert_eq!(reply.text_content(), "Found it.");
    let req = LlmRequest::new([reply.content.unwrap()]);
    let input = &request_body("m", &req).unwrap()["input"];
    assert_eq!(input[0], search);
    assert_eq!(input[1]["phase"], "final_answer");
}

fn feed(events: &[Value]) -> (Vec<LlmResponse>, ResponseStream) {
    let mut stream = ResponseStream::default();
    let mut partials = Vec::new();
    for e in events {
        partials.extend(stream.event(&e.to_string()).unwrap());
    }
    (partials, stream)
}

#[test]
fn a_stream_yields_fragments_then_the_finished_response() {
    let text = |index: u64, delta: &str| json!({"type": "response.output_text.delta", "output_index": index, "delta": delta});
    let summary = |delta: &str| json!({"type": "response.reasoning_summary_text.delta", "output_index": 0, "delta": delta});
    let (partials, stream) = feed(&[
        json!({"type": "response.created", "response": {"status": "in_progress"}}),
        json!({"type": "response.reasoning_summary_part.added", "output_index": 0, "summary_index": 0}),
        summary("One."),
        json!({"type": "response.reasoning_summary_part.added", "output_index": 0, "summary_index": 1}),
        summary("Two."),
        json!({"type": "response.output_item.added", "output_index": 1,
               "item": {"type": "message", "phase": "commentary"}}),
        text(1, "Looking."),
        json!({"type": "response.output_item.added", "output_index": 2,
               "item": {"type": "message", "phase": "final_answer"}}),
        text(2, "Do"),
        text(2, "ne."),
        json!({"type": "response.some_future_event"}),
        json!({"type": "response.completed", "response": {"status": "completed", "output": [
            {"type": "message", "id": "m1", "phase": "commentary",
             "content": [{"type": "output_text", "text": "Looking."}]},
            {"type": "message", "id": "m2", "phase": "final_answer",
             "content": [{"type": "output_text", "text": "Done."}]}
        ]}}),
    ]);
    assert!(partials.iter().all(|p| p.partial));
    let collect = |thought: bool| -> String {
        let parts = partials
            .iter()
            .flat_map(|p| &p.content.as_ref().unwrap().parts);
        parts
            .filter(|p| p.thought == thought)
            .filter_map(Part::as_text)
            .collect()
    };
    assert_eq!(collect(true), "One.\n\nTwo.Looking.");
    assert_eq!(collect(false), "Done.");
    let last = stream.finish().unwrap().pop().unwrap();
    assert!(!last.partial && last.turn_complete);
    assert_eq!(last.text_content(), "Done.");
}

#[test]
fn finished_items_stand_in_for_missing_output() {
    let done = |index: u64, call: &str| {
        json!({"type": "response.output_item.done", "output_index": index, "item":
            {"type": "function_call", "call_id": call, "name": "f", "arguments": "{}"}})
    };
    let (_, stream) = feed(&[
        done(1, "b"),
        done(0, "a"),
        json!({"type": "response.completed", "response": {"status": "completed", "output": []}}),
    ]);
    let content = stream.finish().unwrap().pop().unwrap().content.unwrap();
    let ids: Vec<_> = content
        .function_calls()
        .filter_map(|c| c.id.as_deref())
        .collect();
    assert_eq!(ids, ["a", "b"]);
}

#[test]
fn a_broken_stream_is_an_error() {
    let (_, cut) = feed(&[json!({"type": "response.output_text.delta", "delta": "Hal"})]);
    assert!(matches!(cut.finish(), Err(Error::InvalidResponse(_))));

    for event in [
        json!({"type": "error", "code": "rate_limit_exceeded", "message": "slow down", "param": null}),
        json!({"type": "error", "error": {"code": "rate_limit_exceeded", "message": "slow down"}}),
        json!({"type": "error", "status": 429,
               "error": {"type": "rate_limit_error", "code": "rate_limit_exceeded", "message": "slow down"}}),
    ] {
        let error = ResponseStream::default()
            .event(&event.to_string())
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "openai API error (HTTP 429, rate_limit_exceeded): slow down"
        );
    }
}
