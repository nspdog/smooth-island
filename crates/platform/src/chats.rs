//! Local desktop chats. Read only display names and the state of the most
//! recent turn. Nothing is copied into Smooth's data directory.
use crate::sqlite::Db;
use smooth_core::chats::{phase, thread_id, Chat};
use std::ffi::CStr;
use std::path::Path;
use windows::core::{Result, HSTRING};
use windows::Foundation::Uri;
use windows::System::{Launcher, LauncherOptions};

pub const APP: &str = "OpenAI.Codex_2p2nqsd0c76g0!App";
pub const FILES: [&str; 2] = ["state_5.sqlite", "thread_history_1.sqlite"];

// Exclude helpers, archived chats and other accounts on the same PC. Never
// substitute title, preview, first_user_message or item_json for a missing name.
const THREADS: &CStr = c"
SELECT id, substr(name, 1, 200), coalesce(recency_at, updated_at)
FROM threads
WHERE thread_source = 'user' AND archived = 0 AND attached_thread_parent_id IS NULL
  AND creator_account_id IS (SELECT creator_account_id FROM threads WHERE thread_source = 'user' ORDER BY updated_at DESC LIMIT 1)
  AND creator_user_id IS (SELECT creator_user_id FROM threads WHERE thread_source = 'user' ORDER BY updated_at DESC LIMIT 1)
ORDER BY coalesce(recency_at, updated_at) DESC, id DESC LIMIT 24";
const LAST: &CStr = c"
SELECT turn_id, status, started_at, completed_at FROM thread_turns
WHERE thread_id = ?1 ORDER BY rollout_ordinal DESC LIMIT 1";

pub fn read(home: &Path) -> Option<Vec<Chat>> {
    let rows = Db::open(&home.join(FILES[0]))?.rows(THREADS, 0)?;
    let history = Db::open(&home.join(FILES[1]));
    let now = crate::util::now();
    let mut chats = vec![];
    for row in rows {
        let [id, name, at] = <[String; 3]>::try_from(row).ok()?;
        if !thread_id(&id) {
            continue;
        }
        let latest = history.as_ref().and_then(|db| db.by_text(LAST, &id)).and_then(|mut rows| rows.pop());
        let [turn, status, start, end] = latest.and_then(|r| <[String; 4]>::try_from(r).ok()).unwrap_or_default();
        let started: i64 = start.parse().unwrap_or_default();
        let updated = end.parse().unwrap_or(started).max(at.parse().unwrap_or_default()).clamp(0, now);
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        chats.push(Chat { id, name, updated, turn, phase: phase(&status, started, now) });
    }
    chats.sort_by_key(|c| std::cmp::Reverse(c.updated));
    Some(chats)
}

/// Target the desktop app itself, even if another program also handles codex:.
pub fn open(url: &str) -> Result<bool> {
    let uri = Uri::CreateUri(&HSTRING::from(url))?;
    let options = LauncherOptions::new()?;
    options.SetTargetApplicationPackageFamilyName(&HSTRING::from(APP.split('!').next().unwrap()))?;
    Launcher::LaunchUriWithOptionsAsync(&uri, &options)?.join()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queries_keep_only_current_user_threads_and_their_latest_turn() {
        let db = Db::open(Path::new(":memory:")).unwrap();
        let with = |prefix: &str, query: &CStr| std::ffi::CString::new(format!("{prefix} {}", query.to_str().unwrap())).unwrap();
        let threads = with(
            "WITH threads(id,name,recency_at,updated_at,thread_source,archived,attached_thread_parent_id,creator_account_id,creator_user_id) AS (VALUES
            ('a', 'Daily', 12, 12, 'user', 0, NULL, 1, 1),
            ('b', 'Helper', 13, 13, 'subagent', 0, NULL, 1, 1),
            ('c', 'Archive', 9, 9, 'user', 1, NULL, 1, 1),
            ('d', 'Other user', 8, 8, 'user', 0, NULL, 1, 2),
            ('e', 'Other account', 7, 7, 'user', 0, NULL, 2, 1),
            ('f', 'Attached', 5, 5, 'user', 0, 'a', 1, 1),
            ('g', 'Evening', NULL, 11, 'user', 0, NULL, 1, 1))",
            THREADS,
        );
        assert_eq!(db.rows(&threads, 0).unwrap(), [["a", "Daily", "12"], ["g", "Evening", "11"]]);
        let last = with(
            "WITH thread_turns(thread_id,turn_id,status,started_at,completed_at,rollout_ordinal) AS (VALUES
            ('a', 1, 'completed', 10, 11, 0),
            ('a', 2, 'inProgress', 12, NULL, 5),
            ('b', 3, 'completed', 12, 15, 6))",
            LAST,
        );
        assert_eq!(db.by_text(&last, "a").unwrap(), [["2", "inProgress", "12", ""]]);
    }

    #[test]
    fn absent_databases_are_not_created() {
        let scratch = std::env::temp_dir().join(format!("smooth-chats-{}", std::process::id()));
        assert!(read(&scratch).is_none());
        assert!(!scratch.exists());
    }
}
