//! Memory: searchable knowledge from a user's past sessions.
//!
//! The application decides when a session becomes memory by calling
//! [`MemoryService::add_session_to_memory`] (for example, at the end of a
//! conversation). Agents search it with the
//! [`LoadMemoryTool`](crate::tool::LoadMemoryTool) (the model decides when),
//! the [`PreloadMemoryTool`](crate::tool::PreloadMemoryTool) (every request),
//! or [`CallbackContext::search_memory`](crate::agent::CallbackContext::search_memory).
//! Memory is per user: a search only sees that user's sessions in that app.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::platform::Timestamp;
use crate::session::{Event, Session};
use crate::types::Content;

/// One remembered message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MemoryEntry {
    /// The remembered content.
    pub content: Content,
    /// Who wrote it (`"user"` or an agent name), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// When it was written, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<Timestamp>,
    /// An identifier, such as the source event id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl MemoryEntry {
    /// An entry with the given content and no metadata.
    pub fn new(content: Content) -> Self {
        MemoryEntry {
            content,
            author: None,
            timestamp: None,
            id: None,
        }
    }
}

/// Storage and search for memory.
///
/// Methods return boxed futures so the trait can be used as
/// `Arc<dyn MemoryService>`.
pub trait MemoryService: Send + Sync + 'static {
    /// Adds (or refreshes) a session's events in the user's memory.
    fn add_session_to_memory(&self, session: Session) -> BoxFuture<'_, Result<()>>;

    /// Finds memories of `user_id` in `app_name` relevant to `query`.
    fn search_memory(
        &self,
        app_name: String,
        user_id: String,
        query: String,
    ) -> BoxFuture<'_, Result<Vec<MemoryEntry>>>;
}

/// Keeps memory in process and searches it by keyword overlap.
///
/// A search returns at most ten entries, the ones sharing the most words with
/// the query (ties in the order they were added). Words are runs of letters
/// and digits, compared case-insensitively. Meant for tests and prototypes;
/// unlike ADK Python's version it does not split mixed-script words (for
/// example Japanese text with embedded Latin words).
///
/// ```
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::memory::{InMemoryMemoryService, MemoryService};
/// use adkit::prelude::*;
///
/// let sessions = InMemorySessionService::new();
/// let mut session = sessions.create_session(CreateSessionRequest::new("app", "ada")).await?;
/// let said = Event::new(&Platform::system(), "turn-1", "user")
///     .with_content(Content::user("I am allergic to nuts."));
/// sessions.append_event(&mut session, said).await?;
///
/// let memory = InMemoryMemoryService::new();
/// memory.add_session_to_memory(session).await?;
/// let found = memory.search_memory("app".into(), "ada".into(), "allergic".into()).await?;
/// assert_eq!(found[0].content.text(), "I am allergic to nuts.");
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Default)]
pub struct InMemoryMemoryService {
    /// `(app, user)` → session id → that session's remembered events.
    sessions: Mutex<UserSessions>,
}

const MAX_RESULTS: usize = 10;

/// `(app, user)` → `(session id, remembered events)`, in insertion order.
type UserSessions = BTreeMap<(String, String), Vec<(String, Vec<Event>)>>;

impl InMemoryMemoryService {
    /// An empty service.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, UserSessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The words of `text`: lowercase runs of alphanumeric characters.
fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

impl MemoryService for InMemoryMemoryService {
    fn add_session_to_memory(&self, session: Session) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let events: Vec<Event> = session
                .events
                .into_iter()
                .filter(|e| e.content.as_ref().is_some_and(|c| !c.parts.is_empty()))
                .collect();
            let mut map = self.lock();
            let user = map.entry((session.app_name, session.user_id)).or_default();
            match user.iter_mut().find(|(id, _)| *id == session.id) {
                Some((_, stored)) => *stored = events,
                None => user.push((session.id, events)),
            }
            Ok(())
        })
    }

    fn search_memory(
        &self,
        app_name: String,
        user_id: String,
        query: String,
    ) -> BoxFuture<'_, Result<Vec<MemoryEntry>>> {
        Box::pin(async move {
            let query_words = words(&query);
            if query_words.is_empty() {
                return Ok(Vec::new());
            }
            let map = self.lock();
            let Some(sessions) = map.get(&(app_name, user_id)) else {
                return Ok(Vec::new());
            };
            let mut scored: Vec<(usize, MemoryEntry)> = Vec::new();
            for (_, events) in sessions {
                for event in events {
                    let Some(content) = &event.content else {
                        continue;
                    };
                    let event_words = words(&content.text());
                    let score = query_words
                        .iter()
                        .filter(|w| event_words.contains(*w))
                        .count();
                    if score > 0 {
                        let mut entry = MemoryEntry::new(content.clone());
                        entry.author = Some(event.author.clone());
                        entry.timestamp = Some(event.timestamp);
                        entry.id = Some(event.id.clone());
                        scored.push((score, entry));
                    }
                }
            }
            scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            Ok(scored
                .into_iter()
                .take(MAX_RESULTS)
                .map(|(_, e)| e)
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Platform;

    fn session(id: &str, user: &str, texts: &[(&str, &str)]) -> Session {
        let p = Platform::system();
        let mut s: Session = serde_json::from_value(serde_json::json!({
            "id": id, "appName": "app", "userId": user
        }))
        .unwrap();
        for (author, text) in texts {
            let content = if *author == "user" {
                Content::user(*text)
            } else {
                Content::model(*text)
            };
            s.events
                .push(Event::new(&p, "i", *author).with_content(content));
        }
        s
    }

    #[test]
    fn word_splitting() {
        let w = words("Hello, WORLD! naïve café 42-x");
        for expected in ["hello", "world", "naïve", "café", "42", "x"] {
            assert!(w.contains(expected), "{expected} in {w:?}");
        }
    }

    #[tokio::test]
    async fn search_ranks_by_overlap_and_is_per_user() {
        let m = InMemoryMemoryService::new();
        m.add_session_to_memory(session(
            "s1",
            "u",
            &[
                ("user", "My favorite color is blue"),
                ("bot", "Blue is a nice color"),
            ],
        ))
        .await
        .unwrap();
        m.add_session_to_memory(session("s2", "u", &[("user", "I live in Paris")]))
            .await
            .unwrap();
        m.add_session_to_memory(session(
            "s3",
            "other",
            &[("user", "My favorite color is red")],
        ))
        .await
        .unwrap();

        let r = m
            .search_memory("app".into(), "u".into(), "favorite color?".into())
            .await
            .unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0].content.text(),
            "My favorite color is blue",
            "two matching words ranks first"
        );
        assert_eq!(r[0].author.as_deref(), Some("user"));
        assert!(
            r.iter().all(|e| !e.content.text().contains("red")),
            "other user's memory is invisible"
        );

        assert!(
            m.search_memory("app".into(), "u".into(), "zebra".into())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            m.search_memory("app".into(), "u".into(), "  ".into())
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            m.search_memory("other_app".into(), "u".into(), "paris".into())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn re_adding_a_session_replaces_it() {
        let m = InMemoryMemoryService::new();
        m.add_session_to_memory(session("s1", "u", &[("user", "alpha")]))
            .await
            .unwrap();
        m.add_session_to_memory(session("s1", "u", &[("user", "beta")]))
            .await
            .unwrap();
        assert!(
            m.search_memory("app".into(), "u".into(), "alpha".into())
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            m.search_memory("app".into(), "u".into(), "beta".into())
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn at_most_ten_results() {
        let m = InMemoryMemoryService::new();
        let texts: Vec<(&str, &str)> = (0..15).map(|_| ("user", "rust rocks")).collect();
        m.add_session_to_memory(session("s", "u", &texts))
            .await
            .unwrap();
        assert_eq!(
            m.search_memory("app".into(), "u".into(), "rust".into())
                .await
                .unwrap()
                .len(),
            10
        );
    }
}
