//! Time and identifier sources.
//!
//! Every event id, session id and timestamp `adkit` creates comes from a
//! [`Platform`]. Production code uses [`Platform::system`]; tests inject a
//! [`ManualClock`] and [`SequentialIds`] so event logs are reproducible.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::FutureExt;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

/// A point in time, stored as seconds since the Unix epoch.
///
/// Serializes as a JSON number of (fractional) seconds, matching the
/// `timestamp` field of ADK Python's `Event` and `Session.last_update_time`.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(f64);

impl Timestamp {
    /// The Unix epoch.
    pub const EPOCH: Timestamp = Timestamp(0.0);

    /// Creates a timestamp from seconds since the Unix epoch.
    pub const fn from_secs_f64(secs: f64) -> Self {
        Timestamp(secs)
    }

    /// Returns the seconds since the Unix epoch.
    pub const fn as_secs_f64(self) -> f64 {
        self.0
    }

    /// Converts a [`SystemTime`]. Times before the epoch become negative.
    pub fn from_system_time(t: SystemTime) -> Self {
        match t.duration_since(UNIX_EPOCH) {
            Ok(d) => Timestamp(d.as_secs_f64()),
            Err(e) => Timestamp(-e.duration().as_secs_f64()),
        }
    }

    /// Converts to a [`SystemTime`].
    pub fn to_system_time(self) -> SystemTime {
        if self.0 >= 0.0 {
            UNIX_EPOCH + Duration::from_secs_f64(self.0)
        } else {
            UNIX_EPOCH - Duration::from_secs_f64(-self.0)
        }
    }
}

/// A source of the current time.
pub trait Clock: Send + Sync + 'static {
    /// Returns the current time.
    fn now(&self) -> Timestamp;

    /// Completes after `duration` of real time has passed.
    ///
    /// Graph workflows use it to wait between retries of a failed node and to
    /// time nodes out. The default implementation needs no async runtime: it
    /// uses one timer thread shared by the whole process (`futures-timer`),
    /// and dropping the future cancels the wait. Override it to use your
    /// runtime's timer instead, for example `tokio::time::sleep`.
    fn sleep(&self, duration: Duration) -> BoxFuture<'static, ()> {
        timer_sleep(duration)
    }
}

/// Completes after `duration`, on `futures-timer`'s single shared timer
/// thread rather than a runtime's timer.
fn timer_sleep(duration: Duration) -> BoxFuture<'static, ()> {
    if duration.is_zero() {
        return futures::future::ready(()).boxed();
    }
    futures_timer::Delay::new(duration).boxed()
}

/// A source of unique identifiers for events and sessions.
pub trait IdGenerator: Send + Sync + 'static {
    /// Returns a new identifier, distinct from every earlier one.
    fn new_id(&self) -> String;
}

/// The wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        return Timestamp::from_system_time(SystemTime::now());
        // The standard clock panics in a browser.
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        return Timestamp::from_secs_f64(
            web_time::SystemTime::now()
                .duration_since(web_time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64(),
        );
    }
}

/// Random UUID v4 identifiers.
#[derive(Clone, Copy, Debug, Default)]
pub struct UuidV4;

impl IdGenerator for UuidV4 {
    fn new_id(&self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

/// A clock that only moves when told to. Intended for tests.
#[derive(Debug, Default)]
pub struct ManualClock {
    now: Mutex<f64>,
}

impl ManualClock {
    /// Creates a clock stopped at `start`.
    pub fn new(start: Timestamp) -> Self {
        ManualClock {
            now: Mutex::new(start.0),
        }
    }

    /// Moves the clock forward by `secs` seconds.
    pub fn advance(&self, secs: f64) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) += secs;
    }

    /// Sets the clock to `t`.
    pub fn set(&self, t: Timestamp) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) = t.0;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp(*self.now.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Identifiers `"{prefix}-1"`, `"{prefix}-2"`, ... Intended for tests.
#[derive(Debug)]
pub struct SequentialIds {
    prefix: String,
    next: AtomicU64,
}

impl SequentialIds {
    /// Creates a generator whose ids start with `prefix`.
    pub fn new(prefix: impl Into<String>) -> Self {
        SequentialIds {
            prefix: prefix.into(),
            next: AtomicU64::new(1),
        }
    }
}

impl IdGenerator for SequentialIds {
    fn new_id(&self) -> String {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        format!("{}-{n}", self.prefix)
    }
}

/// A [`Clock`] and an [`IdGenerator`], cheap to clone and share.
///
/// ```
/// use adkit::platform::{ManualClock, Platform, SequentialIds, Timestamp};
///
/// let clock = ManualClock::new(Timestamp::from_secs_f64(1_000.0));
/// let platform = Platform::new(clock, SequentialIds::new("id"));
/// assert_eq!(platform.new_id(), "id-1");
/// assert_eq!(platform.new_id(), "id-2");
/// assert_eq!(platform.now().as_secs_f64(), 1_000.0);
/// ```
#[derive(Clone)]
pub struct Platform {
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
}

impl Platform {
    /// The wall clock and random UUID v4 ids.
    pub fn system() -> Self {
        Platform::new(SystemClock, UuidV4)
    }

    /// A platform from the given clock and id generator.
    pub fn new(clock: impl Clock, ids: impl IdGenerator) -> Self {
        Platform {
            clock: Arc::new(clock),
            ids: Arc::new(ids),
        }
    }

    /// A platform from already-shared parts, so a test can keep a handle to
    /// its [`ManualClock`].
    pub fn from_arcs(clock: Arc<dyn Clock>, ids: Arc<dyn IdGenerator>) -> Self {
        Platform { clock, ids }
    }

    /// Returns the current time.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Returns a new unique identifier.
    pub fn new_id(&self) -> String {
        self.ids.new_id()
    }

    /// Completes after `duration`; see [`Clock::sleep`].
    pub fn sleep(&self, duration: Duration) -> BoxFuture<'static, ()> {
        self.clock.sleep(duration)
    }
}

impl Default for Platform {
    fn default() -> Self {
        Platform::system()
    }
}

impl fmt::Debug for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Platform").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_round_trips_through_system_time() {
        let t = Timestamp::from_secs_f64(1_700_000_000.25);
        let back = Timestamp::from_system_time(t.to_system_time());
        assert!((back.as_secs_f64() - t.as_secs_f64()).abs() < 1e-6);
    }

    #[test]
    fn negative_timestamps_are_supported() {
        let t = Timestamp::from_secs_f64(-10.5);
        let back = Timestamp::from_system_time(t.to_system_time());
        assert!((back.as_secs_f64() + 10.5).abs() < 1e-6);
    }

    #[test]
    fn timestamp_serializes_as_number() {
        let t = Timestamp::from_secs_f64(12.5);
        assert_eq!(serde_json::to_string(&t).unwrap(), "12.5");
        let back: Timestamp = serde_json::from_str("12.5").unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn manual_clock_and_sequential_ids_are_deterministic() {
        let clock = Arc::new(ManualClock::new(Timestamp::from_secs_f64(100.0)));
        let platform = Platform::from_arcs(clock.clone(), Arc::new(SequentialIds::new("ev")));
        assert_eq!(platform.now().as_secs_f64(), 100.0);
        clock.advance(1.5);
        assert_eq!(platform.now().as_secs_f64(), 101.5);
        assert_eq!(platform.new_id(), "ev-1");
        assert_eq!(platform.new_id(), "ev-2");
    }

    #[tokio::test]
    async fn default_sleep_waits_at_least_the_duration() {
        let start = std::time::Instant::now();
        Platform::system().sleep(Duration::from_millis(20)).await;
        assert!(start.elapsed() >= Duration::from_millis(20));
        Platform::system().sleep(Duration::ZERO).await;
    }

    #[test]
    fn uuid_ids_are_unique() {
        let p = Platform::system();
        assert_ne!(p.new_id(), p.new_id());
    }
}
