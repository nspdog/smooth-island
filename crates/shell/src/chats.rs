//! The desktop client's drafts, history and notifications in the AI island.
use crate::app::{App, Tick};
use crate::jobs::{codex_home, Msg};
use crate::overlay::{Side, Slot};
use crate::state::{Field, State, What};
use crate::views::{bar::doing, topic};
use smooth_core::agents::Phase;
use smooth_core::chats::{self, Chat};
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::toast::Click;
use smooth_platform::{chats as desktop, files, notify::Note, util};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Desktop {
    pub watch: Option<files::Watch>,
    turn: u64,
    pending: Option<Chat>,
    native: Option<Instant>,
    fallback: Option<(Instant, String)>,
}

pub struct Notice {
    pub monitor: Option<isize>,
    pub note: Note,
}

impl State {
    fn reads_chats(&self) -> bool {
        self.cfg.ai.chats && self.cfg.ai.codex && self.cfg.bar.zone(Island::Ai).is_some()
    }

    pub fn chat_field(&self) -> bool {
        self.reads_chats() && (self.chats.is_some() || self.app(desktop::APP).is_some())
    }

    pub fn chat_notice(&self, monitor: isize) -> Option<&Note> {
        let notice = self.chat_notice.as_ref()?;
        (!self.cfg.bar.edge.upright() && notice.monitor.is_none_or(|m| m == monitor)).then_some(&notice.note)
    }
}

impl App {
    pub fn read_chats(&mut self) {
        self.chat.turn += 1;
        if !self.st.reads_chats() {
            self.chat.watch = None;
            self.chat.pending = None;
            self.chat.fallback = None;
            self.st.chats = None;
            self.st.chat_notice = None;
            self.st.drafts.remove(&Field::Prompt);
            if self.st.field == Some(Field::Prompt) {
                self.set_field(None);
            }
            self.dirty |= topic::LIMITS;
            return;
        }
        let Some(home) = codex_home().filter(|h| h.is_dir()) else { return };
        if self.chat.watch.is_none() {
            // SQLite also writes shared memory when *reading*. Only wake for
            // changes to the databases and their journals, never the -shm files.
            let link = self.link.clone();
            let paths = desktop::FILES.map(|file| [home.join(file), home.join(format!("{file}-wal"))]);
            let stamp = move || {
                paths.each_ref().map(|files| {
                    files.each_ref().map(|p| {
                        let m = std::fs::File::open(p).ok()?.metadata().ok()?;
                        Some((m.len(), m.modified().ok()?))
                    })
                })
            };
            let mut last = stamp();
            self.chat.watch = files::watch(&home, move || {
                let at = stamp();
                if at != std::mem::replace(&mut last, at) {
                    link.send(Msg::ChatsChanged);
                }
            });
        }
        let (link, turn) = (self.link.clone(), self.chat.turn);
        util::thread("chats", move || link.send(Msg::Chats(turn, desktop::read(&home))));
    }

    pub fn update_chats(&mut self, turn: u64, list: Option<Vec<Chat>>) {
        if turn != self.chat.turn || !self.st.reads_chats() {
            return;
        }
        // A writer may keep a journal open without reporting a timestamp
        // change. Recheck only during real work or while the panel is open.
        if self.panel() == Some(&What::Widget(Island::Ai)) || list.iter().flatten().any(|c| c.phase == Phase::Working) {
            self.after(Tick::Chats, 4000);
        }
        if self.st.chats == list {
            return;
        }
        if let (Some(was), Some(now)) = (&self.st.chats, &list) {
            if let Some(chat) = chats::finished(was, now, util::now()) {
                // Give a native notification a chance to arrive first; it
                // knows more about the answer and how to get back to it.
                self.chat.pending = Some(chat.clone());
                self.later(Tick::ChatFinished, 2000);
            }
        }
        self.st.chats = list;
        self.dirty |= topic::LIMITS;
    }

    /// Native ChatGPT notifications follow the user's regular notification
    /// preferences. On an absent, covered or vertical dock use the usual pill.
    pub fn on_ai_island(&mut self, n: &Note) -> bool {
        if !self.st.reads_chats() || !chats::sender(&n.aumid, &n.app) {
            return false;
        }
        self.chat.pending = None;
        self.chat.native = Some(Instant::now());
        // A late toast about the same thread belongs in notification
        // history, but should not restart a banner that already appeared.
        if self.chat.fallback.as_ref().is_some_and(|(at, name)| at.elapsed() < Duration::from_secs(8) && !name.is_empty() && (n.title == *name || n.body.contains(name))) {
            self.chat.fallback = None;
            return true;
        }
        self.chat_banner(n)
    }

    fn chat_banner(&mut self, n: &Note) -> bool {
        let monitor = self.teller();
        if self.st.cfg.bar.edge.upright() {
            return false;
        }
        self.st.chat_notice = Some(Notice { monitor, note: n.clone() });
        // The layout can drop a widget when it grows on a crowded screen.
        // Check the wider shape too before suppressing the ordinary toast.
        if !self.screens.iter().any(|s| monitor.is_none_or(|m| m == s.m.id) && s.side == Side::Here && s.island(Island::Ai).is_some() && s.resting_island(&self.st, Island::Ai).is_some()) {
            self.st.chat_notice = None;
            self.dirty |= topic::LIMITS;
            return false;
        }
        self.later(Tick::ChatExpire, self.st.cfg.alerts.seconds as u64 * 1000);
        crate::uia::announce(self, &format!("{} {}", n.title, n.body));
        self.dirty |= topic::LIMITS;
        true
    }

    pub fn expire_chat_notice(&mut self) {
        if self.st.chat_notice.is_some() && matches!(self.hover, Some((_, Slot::Bar(Island::Ai), _))) {
            self.after(Tick::ChatExpire, 1000);
        } else {
            self.st.chat_notice = None;
            self.dirty |= topic::LIMITS;
        }
    }

    pub fn chat_finished(&mut self) {
        let Some(chat) = self.chat.pending.take() else { return };
        if self.chat.native.is_some_and(|at| at.elapsed() < Duration::from_secs(8))
            || !self.st.reads_chats()
            || !self.st.cfg.alerts.in_pill
            || self.quiet()
            || !self.st.chats.iter().flatten().any(|c| c.id == chat.id && c.turn == chat.turn && c.phase == chat.phase)
        {
            return;
        }
        let Some(url) = chats::link(&chat.id) else { return };
        let note = Note {
            id: 0,
            aumid: desktop::APP.into(),
            app: "ChatGPT".into(),
            title: if chat.name.is_empty() { "ChatGPT".into() } else { chat.name },
            body: doing(chat.phase).into(),
            at: util::now(),
            click: Some(Click::Open(url)),
            face: None,
            source: None,
            tray: None,
            asks: false,
        };
        if self.st.mutes(&note) {
            return;
        }
        self.chat.fallback = Some((Instant::now(), note.title.clone()));
        if !self.chat_banner(&note) {
            self.say(&note.title, &note.body);
            if let Some(t) = &mut self.st.toast {
                t.note = note;
            }
        }
    }

    pub fn open_chat(&mut self, id: Option<&str>) {
        if id.is_none() && !self.st.chat_field() {
            return;
        }
        let prompt = id.is_none().then(|| self.st.draft(Field::Prompt).to_string());
        let url = match (&prompt, id) {
            (Some(p), _) if p.trim().is_empty() => return,
            (Some(p), _) => chats::draft(p),
            (_, Some(id)) => chats::link(id),
            _ => None,
        };
        let Some(url) = url else { return self.say("ChatGPT", if id.is_some() { tr("That did not work") } else { tr("Shorten the prompt and try again") }) };
        self.expect();
        self.close(false);
        let link = self.link.clone();
        util::thread("chat-open", move || {
            let ok = desktop::open(&url).unwrap_or(false);
            link.send(Msg::ChatOpened(prompt, ok));
        });
    }

    pub fn chat_opened(&mut self, prompt: Option<String>, ok: bool) {
        if !ok {
            self.say("ChatGPT", tr("That did not work"));
        } else if prompt.as_deref() == Some(self.st.draft(Field::Prompt)) {
            // Preserve a draft edited while the desktop client was starting.
            self.st.drafts.remove(&Field::Prompt);
            self.dirty |= topic::EDIT;
        }
    }
}
