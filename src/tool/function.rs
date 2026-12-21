//! [`FunctionTool`]: a tool from a typed async closure.

use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures::future::{BoxFuture, Either, select};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{Tool, ToolContext, validate_function_name};
use crate::model::FunctionDeclaration;
use crate::types::JsonObject;
use crate::{Error, Result};

type NeedsConfirmation = dyn Fn(&JsonObject) -> bool + Send + Sync;
type Handler = dyn Fn(ToolContext, JsonObject) -> BoxFuture<'static, Result<Value>> + Send + Sync;

/// A tool whose arguments are a Rust type and whose body is an async closure.
///
/// The argument schema is derived from `Args` with [`schemars`]; doc comments
/// on fields become descriptions the model sees. Arguments the model sends
/// that do not deserialize into `Args` are reported back to the model as an
/// error, without running the closure.
///
/// ```
/// use adkit::tool::{FunctionTool, ToolContext};
/// use schemars::JsonSchema;
/// use serde::Deserialize;
/// use serde_json::json;
///
/// #[derive(Deserialize, JsonSchema)]
/// struct WeatherArgs {
///     /// City name, e.g. "Paris".
///     city: String,
/// }
///
/// let weather = FunctionTool::new(
///     "get_weather",
///     "Returns the current weather for a city.",
///     |args: WeatherArgs, ctx: ToolContext| async move {
///         ctx.set_state("last_city", args.city.clone());
///         Ok(json!({ "city": args.city, "temp_c": 21 }))
///     },
/// )
/// .unwrap();
/// ```
#[derive(Clone)]
pub struct FunctionTool {
    declaration: FunctionDeclaration,
    handler: Arc<Handler>,
    confirm: Option<Arc<NeedsConfirmation>>,
    long_running: bool,
    timeout: Option<Duration>,
}

impl fmt::Debug for FunctionTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FunctionTool")
            .field("declaration", &self.declaration)
            .finish_non_exhaustive()
    }
}

impl FunctionTool {
    /// A tool named `name`, described by `description`, running `f`.
    ///
    /// Fails if `name` is not a valid function name (1–64 characters from
    /// `a-z A-Z 0-9 _ -`, starting with a letter or `_`).
    pub fn new<Args, Out, F, Fut>(
        name: impl Into<String>,
        description: impl Into<String>,
        f: F,
    ) -> Result<Self>
    where
        Args: DeserializeOwned + JsonSchema + Send + 'static,
        Out: Serialize + 'static,
        F: Fn(Args, ToolContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Out>> + Send + 'static,
    {
        let name = name.into();
        validate_function_name(&name)?;
        let schema = parameters_schema::<Args>();
        let handler = move |ctx: ToolContext,
                            args: JsonObject|
              -> BoxFuture<'static, Result<Value>> {
            let parsed = serde_json::from_value::<Args>(Value::Object(args));
            match parsed {
                Ok(args) => {
                    let fut = f(args, ctx);
                    Box::pin(async move { serde_json::to_value(fut.await?).map_err(Error::from) })
                }
                Err(e) => Box::pin(async move { Err(Error::InvalidArgument(e.to_string())) }),
            }
        };
        Ok(FunctionTool {
            declaration: FunctionDeclaration::new(name, description).with_parameters(schema),
            handler: Arc::new(handler),
            confirm: None,
            long_running: false,
            timeout: None,
        })
    }

    /// Asks the user before every call; see [asking first](super#asking-first).
    #[must_use]
    pub fn require_confirmation(mut self) -> Self {
        self.confirm = Some(Arc::new(|_| true));
        self
    }

    /// Asks the user before the calls for which `f` returns `true`. Calls
    /// whose arguments do not parse as `Args` are asked about too.
    ///
    /// ```
    /// # use adkit::tool::{FunctionTool, ToolContext};
    /// # use schemars::JsonSchema;
    /// # use serde::Deserialize;
    /// #[derive(Deserialize, JsonSchema)]
    /// struct Refund {
    ///     order: String,
    ///     cents: u64,
    /// }
    ///
    /// # fn main() -> adkit::Result<()> {
    /// let refund = FunctionTool::new(
    ///     "refund",
    ///     "Refunds an order.",
    ///     |args: Refund, _: ToolContext| async move { Ok(args.cents) },
    /// )?
    /// .require_confirmation_if(|r: &Refund| r.cents > 5_000);
    /// # let _ = refund;
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn require_confirmation_if<Args, F>(mut self, f: F) -> Self
    where
        Args: DeserializeOwned,
        F: Fn(&Args) -> bool + Send + Sync + 'static,
    {
        self.confirm = Some(Arc::new(move |args| {
            serde_json::from_value(Value::Object(args.clone())).map_or(true, |a| f(&a))
        }));
        self
    }

    /// Marks the tool as one that starts work and returns before it is done;
    /// see [long-running tools](super#long-running-tools). The model is told
    /// not to call it again while it waits.
    #[must_use]
    pub fn long_running(mut self) -> Self {
        if !self.long_running {
            self.long_running = true;
            if !self.declaration.description.is_empty() {
                self.declaration.description.push_str("\n\n");
            }
            self.declaration.description.push_str(LONG_RUNNING_NOTE);
        }
        self
    }

    /// Gives up on a call that takes longer than `timeout`. The model gets
    /// the error, as for any other failure of the tool.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }
}

/// The JSON Schema of `T`, without the `$schema` meta key.
/// ADK's note for the model on long-running tools.
const LONG_RUNNING_NOTE: &str = "NOTE: This is a long-running operation. Do not call this tool again if it has already returned some intermediate or pending status.";

fn parameters_schema<T: JsonSchema>() -> Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null);
    if let Some(obj) = schema.as_object_mut() {
        obj.remove("$schema");
    }
    schema
}

impl Tool for FunctionTool {
    fn name(&self) -> &str {
        &self.declaration.name
    }

    fn declaration(&self) -> FunctionDeclaration {
        self.declaration.clone()
    }

    fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        let Some(timeout) = self.timeout else {
            return (self.handler)(ctx, args);
        };
        let expired = ctx.invocation().platform().sleep(timeout);
        let call = (self.handler)(ctx, args);
        Box::pin(async move {
            match select(call, expired).await {
                Either::Left((result, _)) => result,
                Either::Right(_) => Err(Error::Timeout(timeout)),
            }
        })
    }

    fn is_long_running(&self) -> bool {
        self.long_running
    }

    fn requires_confirmation<'a>(
        &'a self,
        _ctx: &'a ToolContext,
        args: &'a JsonObject,
    ) -> BoxFuture<'a, Result<bool>> {
        let needed = self.confirm.as_ref().is_some_and(|f| f(args));
        Box::pin(async move { Ok(needed) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use serde_json::json;

    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Args {
        /// The city.
        city: String,
        days: Option<u8>,
    }

    #[test]
    fn schema_is_derived_and_cleaned() {
        let t = FunctionTool::new("w", "weather", |_: Args, _| async { Ok(json!({})) }).unwrap();
        let d = t.declaration();
        let s = d.parameters_json_schema.unwrap();
        assert!(s.get("$schema").is_none());
        assert_eq!(s["type"], "object");
        assert_eq!(s["properties"]["city"]["description"], "The city.");
        assert_eq!(s["required"], json!(["city"]));
    }

    #[test]
    fn invalid_name_is_rejected() {
        assert!(FunctionTool::new("bad name", "", |_: Args, _| async { Ok(1) }).is_err());
    }
}
