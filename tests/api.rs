//! Guards on public API properties that are easy to lose by accident and
//! would be breaking changes: thread safety of the main types, object safety
//! of the extension traits, and the error type's shape.

use std::sync::Arc;

use adkit::prelude::*;

fn send_sync<T: Send + Sync + 'static>() {}

#[test]
fn main_types_are_send_sync_and_static() {
    send_sync::<Runner>();
    send_sync::<Event>();
    send_sync::<EventActions>();
    send_sync::<Content>();
    send_sync::<Session>();
    send_sync::<Error>();
    send_sync::<InvocationContext>();
    send_sync::<CallbackContext>();
    send_sync::<LlmAgent>();
    send_sync::<SequentialAgent>();
    send_sync::<ParallelAgent>();
    send_sync::<LoopAgent>();
    send_sync::<FnAgent>();
    send_sync::<FunctionTool>();
    send_sync::<AgentTool>();
    send_sync::<InMemorySessionService>();
    send_sync::<Platform>();
    send_sync::<adkit::graph::Workflow>();
    send_sync::<adkit::graph::NodeContext>();
    send_sync::<adkit::artifact::InMemoryArtifactService>();
    send_sync::<adkit::memory::InMemoryMemoryService>();
    send_sync::<adkit::compaction::CompactionConfig>();
    #[cfg(feature = "gemini")]
    send_sync::<Gemini>();
    #[cfg(feature = "eval")]
    send_sync::<adkit::evaluation::AgentEvaluator>();
    #[cfg(feature = "a2a")]
    {
        send_sync::<adkit::a2a::RemoteA2aAgent>();
        send_sync::<adkit::a2a::A2aServer>();
    }
}

#[test]
fn extension_traits_are_object_safe() {
    // Compiles only if each trait can be used as `dyn Trait`.
    fn object<T: ?Sized>(_: Option<Arc<T>>) {}
    object::<dyn Agent>(None);
    object::<dyn Model>(None);
    object::<dyn Tool>(None);
    object::<dyn Toolset>(None);
    object::<dyn SessionService>(None);
    object::<dyn adkit::artifact::ArtifactService>(None);
    object::<dyn adkit::memory::MemoryService>(None);
    object::<dyn adkit::plugin::Plugin>(None);
    object::<dyn adkit::graph::Node>(None);
    object::<dyn adkit::compaction::EventsSummarizer>(None);
    object::<dyn adkit::platform::Clock>(None);
    object::<dyn adkit::platform::IdGenerator>(None);
}

#[test]
fn errors_are_standard_errors_with_sources() {
    fn std_error<E: std::error::Error + Send + Sync + 'static>(_: &E) {}
    let err = Error::Node {
        node: "n".into(),
        source: Box::new(Error::Timeout(std::time::Duration::from_secs(1))),
    };
    std_error(&err);
    let source = std::error::Error::source(&err).expect("a source");
    assert_eq!(source.to_string(), "timed out after 1s");
    // Errors convert into the boxed errors applications commonly use.
    let boxed: Box<dyn std::error::Error + Send + Sync> = err.into();
    assert!(boxed.to_string().contains("node \"n\" failed"));
}
