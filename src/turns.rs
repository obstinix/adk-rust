//! One turn at a time per session.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::channel::oneshot;

use crate::session::SessionKey;

/// Sessions with a running turn, each with the turns waiting for it to end.
type Table = HashMap<SessionKey, VecDeque<oneshot::Sender<Turn>>>;

/// The running turns of one runner and its clones.
#[derive(Clone, Debug, Default)]
pub(crate) struct Turns(Arc<Mutex<Table>>);

impl Turns {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, key: &SessionKey) -> Turn {
        Turn {
            turns: self.clone(),
            key: Some(key.clone()),
        }
    }

    /// Starts a turn, or returns `None` if one is running.
    pub(crate) fn try_begin(&self, key: &SessionKey) -> Option<Turn> {
        let mut table = self.lock();
        if table.contains_key(key) {
            return None;
        }
        table.insert(key.clone(), VecDeque::new());
        Some(self.start(key))
    }

    /// Starts a turn after those that came before it.
    pub(crate) async fn begin(&self, key: &SessionKey) -> Turn {
        loop {
            let waiting = {
                let mut table = self.lock();
                match table.get_mut(key) {
                    Some(queue) => {
                        let (tx, rx) = oneshot::channel();
                        queue.push_back(tx);
                        rx
                    }
                    None => {
                        table.insert(key.clone(), VecDeque::new());
                        return self.start(key);
                    }
                }
            };
            if let Ok(turn) = waiting.await {
                return turn;
            }
        }
    }
}

/// A running turn. Dropping it lets the next one start.
#[derive(Debug)]
pub(crate) struct Turn {
    turns: Turns,
    /// `None` once handed over.
    key: Option<SessionKey>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let Some(key) = self.key.take() else { return };
        loop {
            let next = {
                let mut table = self.turns.lock();
                match table.get_mut(&key).and_then(VecDeque::pop_front) {
                    Some(next) => next,
                    None => {
                        table.remove(&key);
                        return;
                    }
                }
            };
            // A turn that is sent but never received is dropped by the
            // channel, which runs this again for whoever waits behind it.
            match next.send(self.turns.start(&key)) {
                Ok(()) => return,
                Err(mut gave_up) => gave_up.key = None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::FutureExt;

    fn key() -> SessionKey {
        SessionKey::new("a", "u", "s")
    }

    #[test]
    fn sessions_do_not_block_each_other() {
        let turns = Turns::default();
        let first = turns.try_begin(&key());
        assert!(first.is_some());
        assert!(turns.try_begin(&key()).is_none());
        assert!(turns.try_begin(&SessionKey::new("a", "u", "t")).is_some());
        drop(first);
        assert!(turns.try_begin(&key()).is_some());
        assert!(turns.lock().is_empty(), "nothing is kept for idle sessions");
    }

    #[test]
    fn waiting_turns_start_in_order_and_may_give_up() {
        let turns = Turns::default();
        let k = key();
        let first = turns.try_begin(&k);
        let mut second = Box::pin(turns.begin(&k));
        let mut third = Box::pin(turns.begin(&k));
        let mut fourth = Box::pin(turns.begin(&k));
        assert!((&mut second).now_or_never().is_none());
        assert!((&mut third).now_or_never().is_none());
        assert!((&mut fourth).now_or_never().is_none());

        drop(second);
        drop(first);
        assert!((&mut fourth).now_or_never().is_none());
        // `third` was handed the turn; dropping it unread passes it on.
        drop(third);
        let fourth = (&mut fourth).now_or_never().expect("its turn");
        assert!(turns.try_begin(&k).is_none());
        drop(fourth);
        assert!(turns.lock().is_empty());
    }
}
