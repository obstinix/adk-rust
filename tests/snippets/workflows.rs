pub mod sequential {
    // --8<-- [start:sequential]
    use adkit::prelude::*;

    fn pipeline(model: impl Model + Clone) -> adkit::Result<SequentialAgent> {
        let researcher = LlmAgent::builder("researcher")
            .model(model.clone())
            .instruction("List three facts about the user's topic.")
            .output_key("facts") // stored in session state as "facts"
            .build()?;
        let writer = LlmAgent::builder("writer")
            .model(model)
            .instruction("Write one paragraph from these facts: {facts}")
            .build()?;
        SequentialAgent::builder("pipeline")
            .sub_agent(researcher)
            .sub_agent(writer)
            .build()
    }
    // --8<-- [end:sequential]

    #[tokio::test]
    async fn state_flows_between_agents() {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("1. Rust 1.0 shipped in 2015.")
            .reply_text("Rust reached 1.0 in 2015.");
        let runner = Runner::builder("app", pipeline(model.clone()).unwrap())
            .build()
            .unwrap();
        let reply = runner.ask("u", "s", "Rust").await.unwrap();
        assert_eq!(reply, "Rust reached 1.0 in 2015.");
        let writer_request = &model.requests()[1];
        assert_eq!(
            writer_request.system_instruction.as_ref().unwrap().text(),
            "Write one paragraph from these facts: 1. Rust 1.0 shipped in 2015."
        );
    }
}

pub mod parallel {
    // --8<-- [start:parallel]
    use adkit::prelude::*;

    fn research(model: impl Model + Clone) -> adkit::Result<SequentialAgent> {
        let flights = LlmAgent::builder("flights")
            .model(model.clone())
            .instruction("Find a flight for the trip.")
            .output_key("flight")
            .build()?;
        let hotels = LlmAgent::builder("hotels")
            .model(model.clone())
            .instruction("Find a hotel for the trip.")
            .output_key("hotel")
            .build()?;
        // Both run at the same time, each on its own branch.
        let search = ParallelAgent::builder("search")
            .sub_agent(flights)
            .sub_agent(hotels)
            .build()?;
        let planner = LlmAgent::builder("planner")
            .model(model)
            .instruction("Write an itinerary with {flight} and {hotel}.")
            .build()?;
        SequentialAgent::builder("trip")
            .sub_agent(search)
            .sub_agent(planner)
            .build()
    }
    // --8<-- [end:parallel]

    #[tokio::test]
    async fn branches_feed_the_planner() {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("AF123")
            .reply_text("Hotel du Nord")
            .reply_text("Fly AF123, stay at Hotel du Nord.");
        let runner = Runner::builder("app", research(model).unwrap())
            .build()
            .unwrap();
        let reply = runner.ask("u", "s", "Plan Paris").await.unwrap();
        assert_eq!(reply, "Fly AF123, stay at Hotel du Nord.");
    }
}

pub mod looping {
    // --8<-- [start:loop]
    use adkit::prelude::*;
    use adkit::tool::ExitLoopTool;

    fn refine(model: impl Model + Clone) -> adkit::Result<LoopAgent> {
        let writer = LlmAgent::builder("writer")
            .model(model.clone())
            .instruction("Improve the draft in {draft?} or write a first one.")
            .output_key("draft")
            .build()?;
        let critic = LlmAgent::builder("critic")
            .model(model)
            .instruction("If the draft is good enough, call exit_loop. Otherwise say what to fix.")
            .tool(ExitLoopTool::new())
            .build()?;
        LoopAgent::builder("refine")
            .sub_agent(writer)
            .sub_agent(critic)
            .max_iterations(5) // a safety limit; exit_loop usually ends it first
            .build()
    }
    // --8<-- [end:loop]

    #[tokio::test]
    async fn exit_loop_ends_the_loop() {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("Draft one.")
            .reply_text("Too short.")
            .reply_text("Draft two, longer.")
            .reply_function_call("exit_loop", Default::default());
        let runner = Runner::builder("app", refine(model.clone()).unwrap())
            .build()
            .unwrap();
        runner
            .run("u", "s", Content::user("Write"))
            .for_each(|_| async {})
            .await;
        // Two passes: writer, critic, writer, critic. exit_loop ends the loop
        // at once, without another model call.
        assert_eq!(model.requests().len(), 4);
    }
    use futures::StreamExt;
}
