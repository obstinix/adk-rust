pub mod instructions {
    use adkit::prelude::*;
    use adkit::testing::MockModel;

    // --8<-- [start:instructions]
    fn support_agent(model: impl Model) -> adkit::Result<LlmAgent> {
        LlmAgent::builder("support")
            .description("Answers billing questions.")
            .model(model)
            // {user:plan} reads session state; {tone?} is optional and
            // renders as nothing when the key is missing.
            .instruction("You help a customer on the {user:plan} plan. {tone?}")
            .build()
    }
    // --8<-- [end:instructions]

    #[tokio::test]
    async fn state_fills_the_template() -> adkit::Result<()> {
        let model = MockModel::new("m").reply_text("Hello!");
        let runner = Runner::builder("app", support_agent(model.clone()).unwrap())
            .build()
            .unwrap();
        // --8<-- [start:seed-state]
        runner
            .session_service()
            .create_session(
                CreateSessionRequest::new("app", "u2")
                    .with_session_id("s2")
                    .with_state("user:plan", "pro"),
            )
            .await?;
        // --8<-- [end:seed-state]
        runner.ask("u2", "s2", "Hi").await?;
        assert_eq!(
            model.requests()[0]
                .system_instruction
                .as_ref()
                .unwrap()
                .text(),
            "You help a customer on the pro plan. "
        );
        Ok(())
    }
}

pub mod structured {
    // --8<-- [start:structured]
    use adkit::prelude::*;
    use serde_json::json;

    fn classifier(model: impl Model) -> adkit::Result<LlmAgent> {
        let mut config = GenerateConfig::default().temperature(0.0);
        config.response_mime_type = Some("application/json".into());
        config.response_json_schema = Some(json!({
            "type": "object",
            "properties": {
                "category": { "type": "string", "enum": ["billing", "bug", "other"] },
                "urgent": { "type": "boolean" }
            },
            "required": ["category", "urgent"]
        }));
        LlmAgent::builder("classifier")
            .model(model)
            .instruction("Classify the user's message.")
            .generate_config(config)
            .output_key("ticket") // the JSON reply is stored in state as text
            .build()
    }
    // --8<-- [end:structured]

    #[tokio::test]
    async fn schema_reaches_the_model() {
        let model =
            adkit::testing::MockModel::new("m").reply_text(r#"{"category":"bug","urgent":true}"#);
        let runner = Runner::builder("app", classifier(model.clone()).unwrap())
            .build()
            .unwrap();
        runner.ask("u", "s", "The app crashes").await.unwrap();
        let config = model.requests()[0].config.clone();
        assert_eq!(
            config.response_mime_type.as_deref(),
            Some("application/json")
        );
    }
}

pub mod callbacks {
    use adkit::prelude::*;
    use adkit::testing::MockModel;
    use serde_json::json;

    // --8<-- [start:before-model]
    fn guarded(model: impl Model) -> adkit::Result<LlmAgent> {
        LlmAgent::builder("assistant")
            .model(model)
            .before_model(|_ctx, request: LlmRequest| async move {
                let asked = request
                    .contents
                    .last()
                    .map(|c| c.text())
                    .unwrap_or_default();
                if asked.contains("password") {
                    // Answer in the model's place; the model is not called.
                    return Ok(BeforeModel::Respond(LlmResponse::text(
                        "I can't help with passwords.",
                    )));
                }
                Ok(BeforeModel::Continue(request))
            })
            .build()
    }
    // --8<-- [end:before-model]

    // --8<-- [start:before-tool]
    fn capped(model: impl Model, transfer: impl Tool) -> adkit::Result<LlmAgent> {
        LlmAgent::builder("banker")
            .model(model)
            .tool(transfer)
            .before_tool(|_ctx, call: ToolCall| async move {
                let amount = call
                    .args
                    .get("amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if call.name == "transfer" && amount > 1000.0 {
                    // Skip the tool; the model sees this result instead.
                    return Ok(BeforeTool::Respond(
                        json!({ "error": "amount over the limit" }),
                    ));
                }
                Ok(BeforeTool::Continue(call))
            })
            .build()
    }
    // --8<-- [end:before-tool]

    #[tokio::test]
    async fn guard_answers_without_the_model() {
        let model = MockModel::new("m");
        let runner = Runner::builder("app", guarded(model.clone()).unwrap())
            .build()
            .unwrap();
        let reply = runner.ask("u", "s", "What is my password?").await.unwrap();
        assert_eq!(reply, "I can't help with passwords.");
        assert!(model.requests().is_empty());
    }

    #[tokio::test]
    async fn cap_blocks_large_transfers() {
        let model = MockModel::new("m")
            .reply_function_call(
                "transfer",
                json!({"amount": 5000}).as_object().unwrap().clone(),
            )
            .reply_text("That transfer is over the limit.");
        let transfer = FunctionTool::new(
            "transfer",
            "Moves money.",
            |_: serde_json::Value, _ctx: ToolContext| async move { Ok(json!({ "moved": true })) },
        )
        .unwrap();
        let runner = Runner::builder("app", capped(model.clone(), transfer).unwrap())
            .build()
            .unwrap();
        let reply = runner.ask("u", "s", "Send 5000").await.unwrap();
        assert_eq!(reply, "That transfer is over the limit.");
        let second = &model.requests()[1];
        let result = second
            .contents
            .last()
            .unwrap()
            .function_responses()
            .next()
            .unwrap()
            .clone();
        assert_eq!(result.response["error"], "amount over the limit");
    }
}

pub mod multi_agent {
    use adkit::prelude::*;
    use adkit::testing::MockModel;
    use serde_json::json;

    // --8<-- [start:transfer]
    fn help_desk(model: impl Model + Clone) -> adkit::Result<LlmAgent> {
        let billing = LlmAgent::builder("billing")
            .description("Handles invoices, refunds and payment methods.")
            .model(model.clone())
            .instruction("You handle billing questions.")
            .build()?;
        let tech = LlmAgent::builder("tech_support")
            .description("Handles bugs, crashes and error messages.")
            .model(model.clone())
            .instruction("You handle technical problems.")
            .build()?;
        // The coordinator gets a transfer_to_agent tool listing its sub-agents.
        LlmAgent::builder("coordinator")
            .model(model)
            .instruction("Route the user to the right specialist.")
            .sub_agent(billing)
            .sub_agent(tech)
            .build()
    }
    // --8<-- [end:transfer]

    // --8<-- [start:agent-tool]
    fn writer_with_translator(model: impl Model + Clone) -> adkit::Result<LlmAgent> {
        let translator = LlmAgent::builder("translator")
            .description("Translates text to French.")
            .model(model.clone())
            .instruction("Translate the request to French.")
            .build()?;
        LlmAgent::builder("writer")
            .model(model)
            .instruction("Write the answer, then call translator for a French version.")
            .tool(AgentTool::new(translator)?)
            .build()
    }
    // --8<-- [end:agent-tool]

    #[tokio::test]
    async fn the_specialist_answers_and_keeps_the_conversation() {
        let model = MockModel::new("m")
            .reply_function_call(
                "transfer_to_agent",
                json!({"agent_name": "billing"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .reply_text("Your refund was sent on Monday.")
            .reply_text("Anything else about billing?");
        let runner = Runner::builder("app", help_desk(model.clone()).unwrap())
            .build()
            .unwrap();
        assert_eq!(
            runner.ask("u", "s", "Where is my refund?").await.unwrap(),
            "Your refund was sent on Monday."
        );
        // The next turn goes straight to billing.
        runner.ask("u", "s", "Thanks").await.unwrap();
        let third = &model.requests()[2];
        assert!(
            third
                .system_instruction
                .as_ref()
                .unwrap()
                .text()
                .contains("You handle billing questions.")
        );
    }
}

pub mod custom {
    // --8<-- [start:fn-agent]
    use adkit::prelude::*;
    use futures::stream;

    fn greeter() -> adkit::Result<FnAgent> {
        FnAgent::new("greeter", |ctx: InvocationContext| {
            let name = ctx
                .state("user:name")
                .and_then(|v| v.as_str().map(str::to_owned));
            let text = format!("Hello, {}!", name.as_deref().unwrap_or("there"));
            let event = ctx.new_event().with_content(Content::model(text));
            Box::pin(stream::once(async move { Ok(event) }))
        })
    }
    // --8<-- [end:fn-agent]

    #[tokio::test]
    async fn greets_by_state() {
        let runner = Runner::builder("app", greeter().unwrap()).build().unwrap();
        assert_eq!(runner.ask("u", "s", "hi").await.unwrap(), "Hello, there!");
    }
}

pub mod trait_agent {
    // --8<-- [start:agent-trait]
    use adkit::prelude::*;
    use async_stream::try_stream;

    /// Counts the words of the user's message and remembers the total.
    struct WordCounter;

    impl Agent for WordCounter {
        fn name(&self) -> &str {
            "word_counter"
        }

        fn description(&self) -> &str {
            "Counts words."
        }

        fn run(&self, ctx: InvocationContext) -> EventStream {
            Box::pin(try_stream! {
                let words = ctx.user_content().map(|c| c.text()).unwrap_or_default().split_whitespace().count();
                let total = ctx.state("total_words").and_then(|v| v.as_u64()).unwrap_or(0) + words as u64;
                // State changes travel inside the event and are applied when it is stored.
                yield ctx
                    .new_event()
                    .with_content(Content::model(format!("{words} words, {total} so far.")))
                    .with_state("total_words", total);
            })
        }
    }
    // --8<-- [end:agent-trait]

    #[tokio::test]
    async fn state_accumulates() {
        let runner = Runner::builder("app", WordCounter).build().unwrap();
        assert_eq!(
            runner.ask("u", "s", "one two three").await.unwrap(),
            "3 words, 3 so far."
        );
        assert_eq!(
            runner.ask("u", "s", "four five").await.unwrap(),
            "2 words, 5 so far."
        );
    }
}

pub mod composing {
    // --8<-- [start:compose]
    use adkit::prelude::*;

    /// Two specialists answer at the same time, then an editor writes one text
    /// from what they found.
    fn briefing(model: impl Model + Clone) -> adkit::Result<SequentialAgent> {
        let specialist = |name: &str, topic: &str| {
            LlmAgent::builder(name)
                .model(model.clone())
                .instruction(format!("List the {topic} of the user's idea."))
                .output_key(name) // keeps the reply in session state
                .build()
        };
        let editor = LlmAgent::builder("editor")
            .model(model.clone())
            .instruction("Write a one-page briefing. Risks: {risks} Costs: {costs}")
            .build()?;
        let research = ParallelAgent::builder("research")
            .sub_agent(specialist("risks", "risks")?)
            .sub_agent(specialist("costs", "costs")?)
            .build()?;
        SequentialAgent::builder("briefing")
            .sub_agent(research)
            .sub_agent(editor)
            .build()
    }
    // --8<-- [end:compose]

    #[tokio::test]
    async fn the_editor_reads_both() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("Found.")
            .reply_text("Found.")
            .reply_text("The briefing.");
        let runner = Runner::builder("app", briefing(model.clone())?).build()?;
        assert_eq!(runner.ask("u", "s", "A tea shop").await?, "The briefing.");
        assert_eq!(
            model.requests()[2]
                .system_instruction
                .as_ref()
                .unwrap()
                .text(),
            "Write a one-page briefing. Risks: Found. Costs: Found."
        );
        Ok(())
    }
}

pub mod routing {
    // --8<-- [start:router]
    use adkit::prelude::*;
    use futures::{StreamExt, stream};
    use std::sync::Arc;

    /// Sends the turn to one of two agents. The code decides, not a model.
    struct ByPlan {
        agents: [Arc<dyn Agent>; 2], // free, paid
    }

    impl Agent for ByPlan {
        fn name(&self) -> &str {
            "by_plan"
        }

        // Listing them makes their names known to the whole agent tree.
        fn sub_agents(&self) -> &[Arc<dyn Agent>] {
            &self.agents
        }

        fn run(&self, ctx: InvocationContext) -> EventStream {
            let paid = ctx.state("user:plan").is_some_and(|plan| plan == "paid");
            let chosen = self.agents[usize::from(paid)].clone();
            chosen.run(ctx.with_agent(chosen.clone()))
        }
    }
    // --8<-- [end:router]

    #[tokio::test]
    async fn the_plan_decides() -> adkit::Result<()> {
        let says = |name: &str, text: &'static str| {
            FnAgent::new(name, move |ctx: InvocationContext| {
                let event = ctx.new_event().with_content(Content::model(text));
                stream::once(async move { Ok(event) }).boxed()
            })
        };
        let router = ByPlan {
            agents: [
                Arc::new(says("free", "Free plan.")?),
                Arc::new(says("paid", "Paid plan.")?),
            ],
        };
        let runner = Runner::builder("app", router).build()?;
        assert_eq!(runner.ask("ada", "s1", "hi").await?, "Free plan.");
        let request = CreateSessionRequest::new("app", "bo")
            .with_session_id("s")
            .with_state("user:plan", "paid");
        runner.session_service().create_session(request).await?;
        assert_eq!(runner.ask("bo", "s", "hi").await?, "Paid plan.");
        Ok(())
    }
}
