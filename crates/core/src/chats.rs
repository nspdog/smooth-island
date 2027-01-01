//! Metadata from the local ChatGPT desktop app. A thread name is deliberately
//! different from its title: the latter can contain the entire first prompt.
use crate::agents::Phase;
use crate::search::encode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    pub id: String,
    pub name: String,
    pub updated: i64,
    pub turn: String,
    pub phase: Phase,
}

pub fn thread_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

pub fn link(id: &str) -> Option<String> {
    thread_id(id).then(|| format!("codex://threads/{id}"))
}

pub fn from_link(url: &str) -> Option<&str> {
    url.strip_prefix("codex://threads/").filter(|id| thread_id(id))
}

/// This route pre-fills the desktop composer. Only the user in that app can send it.
pub fn draft(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 30_000 {
        return None;
    }
    let url = format!("codex://threads/new?prompt={}", encode(text));
    (url.len() <= 30_000).then_some(url)
}

pub fn phase(status: &str, started: i64, now: i64) -> Phase {
    match status {
        // A killed client can leave an in-progress turn behind indefinitely.
        "inProgress" if (0..86400).contains(&now.saturating_sub(started)) => Phase::Working,
        "failed" => Phase::Failed,
        "completed" => Phase::Done,
        _ => Phase::Idle,
    }
}

/// Recently finished turns only. Starting the shell, renaming a conversation,
/// interrupting it, or recovering an old database should never notify.
pub fn finished<'a>(before: &[Chat], now: &'a [Chat], at: i64) -> Option<&'a Chat> {
    now.iter().find(|c| {
        matches!(c.phase, Phase::Failed | Phase::Done)
            && !c.turn.is_empty()
            && (0..60).contains(&at.saturating_sub(c.updated))
            && before.iter().any(|b| b.id == c.id && (b.turn == c.turn && b.phase == Phase::Working || !b.turn.is_empty() && b.turn != c.turn))
    })
}

pub fn sender(id: &str, name: &str) -> bool {
    let app = id.to_ascii_lowercase();
    app.starts_with("openai.codex_") || app.starts_with("openai.chatgpt-") || ["ChatGPT", "Codex"].iter().any(|s| name.eq_ignore_ascii_case(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_stay_one_parameter_and_only_thread_ids_are_links() {
        let id = "01234567-89ab-cdef-0123-456789abcdef";
        assert_eq!(link(id).unwrap(), format!("codex://threads/{id}"));
        assert_eq!(from_link(&link(id).unwrap()), Some(id));
        assert!(from_link("codex://threads/new?prompt=example").is_none());
        assert!(["", "settings", "new", &format!("{id}?prompt=evil"), "../threads/new", "______67-89ab-cdef-0123-456789abcdef"].iter().all(|s| link(s).is_none()));
        assert_eq!(draft("  Привет &\"?#  ").unwrap(), "codex://threads/new?prompt=%D0%9F%D1%80%D0%B8%D0%B2%D0%B5%D1%82%20%26%22%3F%23");
        assert!(draft(" ").is_none() && draft(&"📝".repeat(3000)).is_none());
    }

    #[test]
    fn one_notification_per_turn_and_no_initial_storm() {
        let chat = |t: &str, phase| Chat { id: "one".into(), name: "Example".into(), updated: 100, turn: t.into(), phase };
        let before = [chat("1", Phase::Working)];
        let done = [chat("1", Phase::Done)];
        assert!(finished(&before, &done, 110).is_some());
        assert!(finished(&done, &done, 110).is_none());
        assert!(finished(&[], &done, 110).is_none());
        assert!(finished(&before, &done, 170).is_none());
        assert!(finished(&before, &[chat("1", Phase::Idle)], 110).is_none());
        assert!(finished(&done, &[chat("2", Phase::Failed)], 110).is_some());
        assert_eq!(phase("inProgress", 1, 200_000), Phase::Idle);
        assert_eq!(phase("inProgress", 100, 105), Phase::Working);
        assert!(sender("OpenAI.Codex_abc!App", "") && sender("", "ChatGPT") && !sender("Chrome", "ChatGPT Notes"));
    }
}
