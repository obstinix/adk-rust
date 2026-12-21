pub mod function {
    // --8<-- [start:function-tool]
    use adkit::prelude::*;
    use schemars::JsonSchema;
    use serde::Deserialize;
    use serde_json::json;

    /// The arguments the model must provide. Doc comments become the
    /// parameter descriptions in the tool's JSON schema.
    #[derive(Deserialize, JsonSchema)]
    struct OrderLookup {
        /// The order number, for example "A-1042".
        order_id: String,
        /// Include the shipping history.
        #[serde(default)]
        with_history: bool,
    }

    fn order_tool() -> adkit::Result<FunctionTool> {
        FunctionTool::new(
            "lookup_order",
            "Looks up an order's status by its number.",
            |args: OrderLookup, ctx: ToolContext| async move {
                if !args.order_id.starts_with("A-") {
                    // An Err is reported to the model as {"error": "..."}.
                    return Err(adkit::Error::InvalidArgument(format!(
                        "unknown order {}",
                        args.order_id
                    )));
                }
                ctx.set_state("last_order", args.order_id.clone()); // tools can change state
                Ok(
                    json!({ "order_id": args.order_id, "status": "shipped", "history": args.with_history }),
                )
            },
        )
    }
    // --8<-- [end:function-tool]

    #[test]
    fn schema_comes_from_the_type() {
        let decl = order_tool().unwrap().declaration();
        let schema = decl.parameters_json_schema.unwrap();
        assert_eq!(schema["required"], json!(["order_id"]));
        assert_eq!(
            schema["properties"]["order_id"]["description"],
            "The order number, for example \"A-1042\"."
        );
    }

    #[tokio::test]
    async fn errors_reach_the_model() {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "lookup_order",
                json!({"order_id": "Z-9"}).as_object().unwrap().clone(),
            )
            .reply_text("I could not find that order.");
        let agent = LlmAgent::builder("support")
            .model(model.clone())
            .tool(order_tool().unwrap())
            .build()
            .unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        assert_eq!(
            runner.ask("u", "s", "Where is Z-9?").await.unwrap(),
            "I could not find that order."
        );
        let sent = model.requests()[1]
            .contents
            .last()
            .unwrap()
            .function_responses()
            .next()
            .unwrap()
            .clone();
        assert_eq!(
            sent.response["error"],
            "invalid argument: unknown order Z-9"
        );
    }
}

pub mod confirmation {
    use adkit::testing::MockModel;
    use serde_json::json;

    // --8<-- [start:confirm-tool]
    use adkit::prelude::*;
    use schemars::JsonSchema;
    use serde::Deserialize;

    #[derive(Deserialize, JsonSchema)]
    struct Refund {
        order: String,
        cents: u64,
    }

    fn refund_tool() -> adkit::Result<FunctionTool> {
        let tool = FunctionTool::new(
            "refund",
            "Refunds an order.",
            |refund: Refund, _ctx: ToolContext| async move {
                // Call your payment provider here.
                Ok(format!(
                    "refunded {} cents for {}",
                    refund.cents, refund.order
                ))
            },
        )?;
        Ok(tool.require_confirmation_if(|refund: &Refund| refund.cents > 5_000))
    }
    // --8<-- [end:confirm-tool]

    // --8<-- [start:confirm-run]
    use futures::StreamExt;

    async fn refund_with_approval(runner: &Runner) -> adkit::Result<()> {
        let mut requests = Vec::new();
        let mut turn = runner.run("ada", "s1", Content::user("Refund order A-1042."));
        while let Some(event) = turn.next().await {
            requests.extend(event?.confirmation_requests());
        }

        // Show each request (`call`, `hint`, `payload`) and collect the answers.
        let answers = requests.iter().map(|request| {
            if request.call.args["cents"].as_u64() < Some(20_000) {
                request.approve()
            } else {
                request.reject()
            }
        });

        let mut turn = runner.run("ada", "s1", Content::new(Role::User, answers));
        while let Some(event) = turn.next().await {
            println!("{}", event?.text());
        }
        Ok(())
    }
    // --8<-- [end:confirm-run]

    #[tokio::test]
    async fn the_refund_runs_after_approval() {
        let args = json!({"order": "A-1042", "cents": 12_000});
        let model = MockModel::new("m")
            .reply_function_call("refund", args.as_object().unwrap().clone())
            .reply_text("Refunded.");
        let agent = LlmAgent::builder("support")
            .model(model.clone())
            .tool(refund_tool().unwrap())
            .build()
            .unwrap();
        let runner = Runner::builder("shop", agent).build().unwrap();
        refund_with_approval(&runner).await.unwrap();
        let seen = model.requests()[1].contents[2].clone();
        assert_eq!(
            seen.function_responses().next().unwrap().response["result"],
            "refunded 12000 cents for A-1042"
        );
    }

    #[test]
    fn one_rule_for_an_agent() {
        let build = |model: MockModel| -> adkit::Result<LlmAgent> {
            // --8<-- [start:confirm-agent]
            let agent = LlmAgent::builder("ops")
                .model(model)
                .tool(refund_tool()?)
                .confirm_tools(|call| !call.name.starts_with("get_"))
                .build()?;
            // --8<-- [end:confirm-agent]
            Ok(agent)
        };
        build(MockModel::new("m")).unwrap();
    }

    #[test]
    fn asking_from_inside() {
        #[derive(Deserialize, JsonSchema)]
        struct Trip {
            to: String,
        }
        async fn price_of(_: &str) -> u64 {
            180
        }
        // --8<-- [start:confirm-inside]
        use adkit::tool::ToolConfirmation;

        let book = FunctionTool::new(
            "book_train",
            "Books a train.",
            |trip: Trip, ctx: ToolContext| async move {
                let price = price_of(&trip.to).await;
                let Some(answer) = ctx.tool_confirmation() else {
                    let question = format!("Book {} for {price} euros?", trip.to);
                    ctx.request_confirmation(
                        ToolConfirmation::request(question)
                            .with_payload(json!({ "seats": ["window", "aisle"] })),
                    )?;
                    return Ok(json!({ "status": "waiting for the traveller" }));
                };
                Ok(json!({ "booked": trip.to, "seat": answer.payload }))
            },
        );
        // --8<-- [end:confirm-inside]
        book.unwrap();
    }
}

pub mod long_running {
    use adkit::prelude::*;
    use adkit::testing::MockModel;
    use serde_json::json;

    async fn start_render() -> adkit::Result<()> {
        Ok(())
    }

    #[tokio::test]
    async fn a_render_reports_back() -> adkit::Result<()> {
        // --8<-- [start:long-running]
        let render = FunctionTool::new(
            "render_video",
            "Renders the edited video.",
            |_: serde_json::Value, ctx: ToolContext| async move {
                start_render().await?;
                // The worker needs the id to report back.
                Ok(json!({ "status": "queued", "ticket": ctx.function_call_id() }))
            },
        )?
        .long_running();
        // --8<-- [end:long-running]

        let model = MockModel::new("m")
            .reply_function_call("render_video", Default::default())
            .reply_text("It is rendering.")
            .reply_text("Your video is ready.");
        let agent = LlmAgent::builder("studio")
            .model(model.clone())
            .tool(render)
            .build()?;
        let runner = Runner::builder("studio", agent).build()?;
        runner.ask("ada", "s1", "Render it.").await?;
        let call_id = model.requests()[1].contents[1]
            .function_calls()
            .next()
            .and_then(|c| c.id.clone())
            .unwrap();

        // --8<-- [start:long-running-done]
        let result = json!({ "url": "https://example.com/film.mp4" });
        let done = FunctionResponse::new("render_video", result.as_object().unwrap().clone())
            .with_id(call_id);
        let message = Content::new(Role::User, [Part::function_response(done)]);
        let turn = runner.run("ada", "s1", message);
        // --8<-- [end:long-running-done]
        use futures::StreamExt;
        let events: Vec<_> = turn.collect().await;
        assert_eq!(events[0].as_ref().unwrap().text(), "Your video is ready.");
        Ok(())
    }
}

pub mod by_hand {
    // --8<-- [start:tool-trait]
    use adkit::prelude::*;
    use adkit::types::JsonObject;
    use futures::future::BoxFuture;
    use serde_json::{Value, json};

    /// Runs a named report. The names, and so the schema, are known only when
    /// the program starts.
    struct ReportTool {
        reports: Vec<String>,
    }

    impl Tool for ReportTool {
        fn name(&self) -> &str {
            "run_report"
        }

        fn declaration(&self) -> FunctionDeclaration {
            FunctionDeclaration::new("run_report", "Runs one of the saved reports.")
                .with_parameters(json!({
                    "type": "object",
                    "properties": { "report": { "type": "string", "enum": self.reports } },
                    "required": ["report"],
                }))
        }

        fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, adkit::Result<Value>> {
            Box::pin(async move {
                let report = args
                    .get("report")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !self.reports.iter().any(|r| r == report) {
                    return Err(adkit::Error::InvalidArgument(format!(
                        "no report {report:?}"
                    )));
                }
                ctx.set_state("last_report", report);
                Ok(json!({ "report": report, "rows": 12 }))
            })
        }
    }
    // --8<-- [end:tool-trait]

    // --8<-- [start:toolset]
    use adkit::tool::Toolset;
    use std::sync::Arc;

    /// Offers the report tool only to signed-in users.
    struct Reports {
        tool: Arc<dyn Tool>,
    }

    impl Toolset for Reports {
        fn tools<'a>(
            &'a self,
            ctx: &'a ToolContext,
        ) -> BoxFuture<'a, adkit::Result<Vec<Arc<dyn Tool>>>> {
            Box::pin(async move {
                let signed_in = ctx.state("user:signed_in") == Some(json!(true));
                Ok(if signed_in {
                    vec![self.tool.clone()]
                } else {
                    Vec::new()
                })
            })
        }
    }
    // --8<-- [end:toolset]

    #[tokio::test]
    async fn offered_after_signing_in() -> adkit::Result<()> {
        let call = json!({"report": "sales"}).as_object().unwrap().clone();
        let model = adkit::testing::MockModel::new("m")
            .reply_text("Please sign in.")
            .reply_function_call("run_report", call)
            .reply_text("12 rows.");
        let tool = Arc::new(ReportTool {
            reports: vec!["sales".into()],
        });
        let agent = LlmAgent::builder("analyst")
            .model(model.clone())
            .toolset(Reports { tool })
            .build()?;
        let runner = Runner::builder("app", agent).build()?;
        runner.ask("ada", "s1", "Run sales").await?;
        assert!(model.requests()[0].tools.is_empty());

        let signed_in = CreateSessionRequest::new("app", "ada")
            .with_session_id("s2")
            .with_state("user:signed_in", true);
        runner.session_service().create_session(signed_in).await?;
        assert_eq!(runner.ask("ada", "s2", "Run sales").await?, "12 rows.");
        assert_eq!(model.requests()[1].tools[0].name, "run_report");
        Ok(())
    }
}

pub mod built_in {
    use adkit::prelude::*;
    use adkit::testing::MockModel;

    // --8<-- [start:exit-loop]
    fn polish(writer: LlmAgent, model: impl Model) -> adkit::Result<LoopAgent> {
        let critic = LlmAgent::builder("critic")
            .model(model)
            .instruction(
                "Review the draft. If it needs no more changes, call exit_loop. \
                 Otherwise list the changes.",
            )
            .tool(ExitLoopTool::new())
            .build()?;
        LoopAgent::builder("polish")
            .sub_agent(writer)
            .sub_agent(critic)
            .max_iterations(5) // in case the critic is never satisfied
            .build()
    }
    // --8<-- [end:exit-loop]

    #[tokio::test]
    async fn the_critic_ends_the_loop() -> adkit::Result<()> {
        let writes = MockModel::new("w")
            .reply_text("Draft 1")
            .reply_text("Draft 2");
        let reviews = MockModel::new("c")
            .reply_text("Shorter.")
            .reply_function_call("exit_loop", Default::default());
        let writer = LlmAgent::builder("writer").model(writes.clone()).build()?;
        let runner = Runner::builder("app", polish(writer, reviews.clone())?).build()?;
        runner.ask("u", "s", "Write").await?;
        assert_eq!((writes.remaining(), reviews.remaining()), (0, 0));
        Ok(())
    }

    // --8<-- [start:preload]
    use adkit::memory::InMemoryMemoryService;
    use adkit::tool::{LoadArtifactsTool, LoadMemoryTool, PreloadMemoryTool};

    fn helper(model: impl Model) -> adkit::Result<LlmAgent> {
        LlmAgent::builder("helper")
            .model(model)
            .tool(PreloadMemoryTool::new()) // adds what fits the message, every time
            .tool(LoadMemoryTool::new()) // lets the model search for more
            .tool(LoadArtifactsTool::new()) // lets the model open the user's files
            .build()
    }
    // --8<-- [end:preload]

    #[tokio::test]
    async fn preloaded_memories_precede_the_message() -> adkit::Result<()> {
        use adkit::artifact::InMemoryArtifactService;
        let model = MockModel::new("m").reply_text("Noted.").reply_text("Teal.");
        let runner = Runner::builder("app", helper(model.clone())?)
            .memory_service(InMemoryMemoryService::new())
            .artifact_service(InMemoryArtifactService::new())
            .build()?;
        runner.ask("u", "s1", "My favourite colour is teal").await?;
        let key = SessionKey::new("app", "u", "s1");
        let old = runner
            .session_service()
            .get_session(GetSessionRequest::new(key))
            .await?;
        runner
            .memory_service()
            .unwrap()
            .add_session_to_memory(old.unwrap())
            .await?;
        runner
            .ask("u", "s2", "What is my favourite colour?")
            .await?;

        let request = &model.requests()[1];
        let names: Vec<_> = request.tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["load_memory", "load_artifacts"]); // preload_memory is not declared
        let [memories, question] = request.contents.as_slice() else {
            panic!("{request:?}")
        };
        assert_eq!(memories.role, Some(Role::User));
        assert!(
            memories.text().contains("<PAST_CONVERSATIONS>"),
            "{}",
            memories.text()
        );
        assert!(memories.text().contains("teal"));
        assert_eq!(question.text(), "What is my favourite colour?");
        Ok(())
    }
}
