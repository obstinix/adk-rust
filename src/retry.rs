//! [`RetryPolicy`]: when to try again, and how long to wait first.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::Error;

type RetryIf = dyn Fn(&Error) -> bool + Send + Sync;

/// How often, and how long apart, something that failed is tried again: a
/// [graph node](crate::graph::WorkflowBuilder::retry), or a request to a
/// model provider (`GeminiBuilder::retry`, `OpenAiBuilder::retry`).
///
/// The delay before retry `n` (counting from 1) is
/// `initial_delay * backoff_factor^(n-1)`, capped at `max_delay`, then
/// moved randomly by up to `jitter` times itself in either direction. The
/// defaults match ADK: 5 attempts in total, 1 s initial delay, 60 s cap,
/// factor 2, jitter 1.0.
///
/// ```
/// use adkit::model::RetryPolicy;
/// use std::time::Duration;
///
/// let policy = RetryPolicy::new()
///     .max_attempts(3)
///     .initial_delay(Duration::from_millis(200))
///     .jitter(0.0);
/// assert_eq!(policy.delay(1), Duration::from_millis(200));
/// assert_eq!(policy.delay(2), Duration::from_millis(400));
/// ```
#[derive(Clone)]
pub struct RetryPolicy {
    max_attempts: u32,
    initial_delay: Duration,
    max_delay: Duration,
    backoff_factor: f64,
    jitter: f64,
    retry_if: Option<Arc<RetryIf>>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            max_attempts: 5,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
            backoff_factor: 2.0,
            jitter: 1.0,
            retry_if: None,
        }
    }
}

impl fmt::Debug for RetryPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetryPolicy")
            .field("max_attempts", &self.max_attempts)
            .field("initial_delay", &self.initial_delay)
            .field("max_delay", &self.max_delay)
            .field("backoff_factor", &self.backoff_factor)
            .field("jitter", &self.jitter)
            .finish_non_exhaustive()
    }
}

impl RetryPolicy {
    /// The default policy.
    pub fn new() -> Self {
        RetryPolicy::default()
    }

    /// Total number of attempts, including the first. 1 or less means no
    /// retries.
    pub fn max_attempts(mut self, n: u32) -> Self {
        self.max_attempts = n;
        self
    }

    /// Delay before the first retry.
    pub fn initial_delay(mut self, delay: Duration) -> Self {
        self.initial_delay = delay;
        self
    }

    /// Longest delay between attempts, before jitter.
    pub fn max_delay(mut self, delay: Duration) -> Self {
        self.max_delay = delay;
        self
    }

    /// How much longer each delay is than the one before.
    pub fn backoff_factor(mut self, factor: f64) -> Self {
        self.backoff_factor = factor;
        self
    }

    /// Random variation of each delay, as a fraction of it (0 for none).
    pub fn jitter(mut self, jitter: f64) -> Self {
        self.jitter = jitter;
        self
    }

    /// No retries: one attempt.
    pub fn none() -> Self {
        RetryPolicy::default().max_attempts(1)
    }

    /// Retries only errors for which `f` returns `true`.
    ///
    /// By default a graph node is retried after every error except
    /// [`Error::Workflow`], which reports a broken graph rule that a rerun
    /// would break again; a model request is retried after errors that
    /// [may pass](Error::is_transient).
    pub fn retry_if(mut self, f: impl Fn(&Error) -> bool + Send + Sync + 'static) -> Self {
        self.retry_if = Some(Arc::new(f));
        self
    }

    /// Whether to retry after `failed_attempts` attempts have failed, the
    /// last with `error`. `default` decides when no
    /// [`retry_if`](Self::retry_if) is set.
    pub(crate) fn should_retry(
        &self,
        error: &Error,
        failed_attempts: u32,
        default: fn(&Error) -> bool,
    ) -> bool {
        failed_attempts < self.max_attempts
            && match &self.retry_if {
                Some(f) => f(error),
                None => default(error),
            }
    }

    /// The longest wait this policy allows.
    #[cfg(any(feature = "gemini", feature = "openai"))]
    pub(crate) fn longest_delay(&self) -> Duration {
        self.max_delay
    }

    /// The delay before the retry that follows `failed_attempts` failures.
    pub fn delay(&self, failed_attempts: u32) -> Duration {
        if failed_attempts == 0 {
            return Duration::ZERO;
        }
        let factor = if self.backoff_factor > 0.0 {
            self.backoff_factor
        } else {
            1.0
        };
        let mut delay = self.initial_delay.as_secs_f64();
        for _ in 1..failed_attempts {
            delay *= factor;
        }
        let max = self.max_delay.as_secs_f64();
        if max > 0.0 && delay > max {
            delay = max;
        }
        if self.jitter > 0.0 {
            delay += (random_unit() * 2.0 - 1.0) * self.jitter * delay;
        }
        Duration::try_from_secs_f64(delay.max(0.0)).unwrap_or(self.max_delay)
    }
}

/// A random number in `[0, 1)`.
fn random_unit() -> f64 {
    let bits = uuid::Uuid::new_v4().as_u128() as u64 >> 11;
    bits as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node_default(e: &Error) -> bool {
        !matches!(e, Error::Workflow(_))
    }

    #[test]
    fn retry_delays_back_off_and_cap() {
        let policy = RetryPolicy::new()
            .initial_delay(Duration::from_secs(1))
            .max_delay(Duration::from_secs(5))
            .backoff_factor(2.0)
            .jitter(0.0);
        let delays: Vec<u64> = (0..6).map(|n| policy.delay(n).as_secs()).collect();
        assert_eq!(delays, [0, 1, 2, 4, 5, 5]);
    }

    #[test]
    fn jitter_stays_within_bounds() {
        let policy = RetryPolicy::new()
            .initial_delay(Duration::from_secs(10))
            .jitter(0.5);
        for _ in 0..200 {
            let d = policy.delay(1).as_secs_f64();
            assert!((5.0..=15.0).contains(&d), "{d}");
        }
    }

    #[test]
    fn retry_decisions() {
        let policy = RetryPolicy::new().max_attempts(3);
        let other = Error::InvalidResponse("x".into());
        assert!(policy.should_retry(&other, 1, node_default));
        assert!(policy.should_retry(&other, 2, node_default));
        assert!(!policy.should_retry(&other, 3, node_default));
        assert!(!policy.should_retry(&Error::Workflow("x".into()), 1, node_default));
        assert!(
            !RetryPolicy::new()
                .max_attempts(1)
                .should_retry(&other, 1, node_default)
        );
        let only_timeouts = RetryPolicy::new().retry_if(|e| matches!(e, Error::Timeout(_)));
        assert!(!only_timeouts.should_retry(&other, 1, node_default));
        assert!(only_timeouts.should_retry(
            &Error::Timeout(Duration::from_secs(1)),
            1,
            node_default
        ));
    }
}
