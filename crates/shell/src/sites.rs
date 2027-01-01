//! Pinned Chrome windows. A window belongs to a button for its entire life, even if
//! another tab becomes active. Never infer that relationship from a window title.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::surface::{Poke, LEAP};
use smooth_core::i18n::tr;
use smooth_core::sites::{Page, Site};
use smooth_platform::{chrome, util, wins};
use std::collections::HashMap;
use std::time::Instant;

pub struct Drag {
    pub hwnd: isize,
    pub started: Instant,
    pub hint: Option<(isize, i32, i32)>,
}

#[derive(Default)]
pub struct Tabs {
    pub drag: Option<Drag>,
    windows: HashMap<isize, (u32, String)>,
}

impl Tabs {
    pub fn clean(&mut self, sites: &std::collections::BTreeMap<String, Site>) {
        self.windows.retain(|h, (pid, id)| sites.contains_key(id) && wins::pid(util::hwnd(*h)) == *pid);
    }

    pub fn owner(&self, w: &wins::Win) -> Option<&String> {
        let (pid, id) = self.windows.get(&w.hwnd)?;
        (*pid == w.pid && chrome::chrome(&w.exe)).then_some(id)
    }
}

pub enum Drop {
    /// OLE supplies the address directly.
    Link(Page),
    /// Chrome's tab strip supplies a separate window instead. Keep it.
    Window(isize, (i32, i32)),
}

pub struct Pin {
    id: String,
    site: Site,
    after: Option<String>,
    window: Option<(isize, u32)>,
}

/// Dealing with Chrome, the vault or icons must not block drawing.
pub fn dropped(link: &Link, what: Drop, after: Option<String>) {
    let link = link.clone();
    util::thread("tab", move || {
        let (page, window) = match what {
            Drop::Link(page) => (page, None),
            Drop::Window(h, (x, y)) => {
                let Some((pid, page)) = chrome::detached(h) else {
                    return link.send(Msg::NotOpened(tr("Drag the address instead").into()));
                };
                // Chrome can leave all but the title bar below the screen after a tear-off.
                if wins::foreground() == h {
                    if let Some(place) = wins::landing(h, x, y) {
                        wins::move_to(h, &place);
                    }
                }
                (page, Some((h, pid)))
            }
        };
        let id = page.id();
        link.send(Msg::Page(Pin { id: id.clone(), site: chrome::keep(&page), after, window }));
        if let Some(p) = chrome::favicon(page) {
            link.send(Msg::Icon(id, Some(crate::icons::round(p))));
        }
    });
}

impl App {
    pub fn pin_page(&mut self, pin: Pin) {
        let Pin { id, site, after, window } = pin;
        if self.st.cfg.bar.locked {
            return;
        }
        let st = &mut self.st;
        smooth_core::tasks::put(&mut st.order, std::slice::from_ref(&id), after.as_deref());
        let pins = st.order.iter().filter(|o| **o == id || st.pins().contains(o)).cloned().collect();
        self.set(|c| {
            c.bar.hidden_apps.retain(|h| *h != id);
            c.bar.pins = Some(pins);
            c.bar.sites.insert(id.clone(), site);
        });
        if let Some(window) = window {
            self.page_window(id.clone(), window);
            self.poke(&id, Poke::Hop(LEAP));
        } else {
            self.launch(id, false);
        }
    }
    pub fn open_page(&self, id: String) {
        let link = self.link.clone();
        let site = self.st.cfg.bar.sites.get(&id).cloned();
        util::thread("chrome", move || match site.as_ref().and_then(|s| chrome::open(&id, s)) {
            Some(window) => link.send(Msg::PageWindow(id, window)),
            None => link.send(Msg::NotOpened("Google Chrome".into())),
        });
    }
    pub fn page_window(&mut self, id: String, (h, pid): (isize, u32)) {
        if self.st.cfg.bar.sites.contains_key(&id) && wins::pid(util::hwnd(h)) == pid {
            self.tabs.windows.insert(h, (pid, id));
            self.windows();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_chrome_window_does_not_change_its_owner_with_its_tabs() {
        let mut tabs = Tabs::default();
        let id = Page::parse("https://example.org").unwrap().id();
        tabs.windows.insert(42, (100, id.clone()));
        let mut w = wins::Win { hwnd: 42, title: "Page".into(), aumid: "Chrome".into(), exe: "chrome.exe".into(), pid: 100, minimized: false, monitor: 1 };
        assert_eq!(tabs.owner(&w), Some(&id));
        w.title = "New tab".into();
        assert_eq!(tabs.owner(&w), Some(&id));
        w.hwnd = 43;
        assert_eq!(tabs.owner(&w), None, "ordinary Chrome window in the same process");
        w.hwnd = 42;
        w.pid = 101;
        assert_eq!(tabs.owner(&w), None, "recycled HWND");
        w.pid = 100;
        tabs.clean(&Default::default());
        assert_eq!(tabs.owner(&w), None, "unpin returns it to ordinary Chrome");
    }
}
