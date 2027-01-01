//! A detached Chrome tab is already a normal, independent browser window. Keep it
//! (including unsaved page state). Later starts ask Chrome for another full window.
use crate::{image, util, vault, web, wins};
use smooth_core::sites::{cache_key, Page, Site};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindowRect, GA_ROOT};

pub const CLASS: &str = "Chrome_WidgetWin_1";

pub fn chrome(exe: &str) -> bool {
    exe.rsplit(['\\', '/']).next().is_some_and(|s| s.eq_ignore_ascii_case("chrome.exe"))
}

fn program() -> Option<PathBuf> {
    let standard = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].into_iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join(r"Google\Chrome\Application\chrome.exe"));
    let registered = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(|root| {
        let exe = util::reg_text(root, r"Software\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe", "")?;
        Some(PathBuf::from(exe.trim_matches('"')))
    });
    standard.chain(registered).find(|p| p.is_absolute() && chrome(&p.to_string_lossy()) && p.is_file())
}

/// Called for a shown or moving top-level window on the WinEvent thread. Chrome,
/// Edge and Electron all share this class, so check the executable as well.
pub(crate) fn dragging(h: HWND) -> bool {
    unsafe { held() && GetAncestor(h, GA_ROOT) == h && util::process_path(wins::pid(h)).is_some_and(|path| chrome(&path)) }
}

pub fn held() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 }
}

pub fn cancelled() -> bool {
    unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) < 0 }
}

/// Do not pin a transient popup, a cancelled tear-off or a window being resized by its bottom border.
pub fn under_pointer(h: isize, (x, y): (i32, i32)) -> bool {
    let h = util::hwnd(h);
    unsafe {
        let mut r = RECT::default();
        let strip = 85 * GetDpiForWindow(h).max(96) as i32 / 96;
        GetWindowRect(h, &mut r).is_ok() && x >= r.left && x < r.right && (r.top - 8..r.top + strip).contains(&y) && r.bottom - r.top > strip
    }
}

/// Read Chrome's own address box only, after a drop on the app strip. Never descend
/// into a web document, focus a field, send keys or replace the clipboard.
fn address(h: isize) -> Option<Page> {
    unsafe {
        let automation: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = automation.SetConnectionTimeout(800);
        let _ = automation.SetTransactionTimeout(800);
        let root = automation.ElementFromHandle(util::hwnd(h)).ok()?;
        let walker = automation.ControlViewWalker().ok()?;
        let leaves = [UIA_DocumentControlTypeId, UIA_TabControlTypeId, UIA_TabItemControlTypeId, UIA_ButtonControlTypeId, UIA_TextControlTypeId];
        let mut left = 300;
        let mut stack = vec![root];
        while let Some(parent) = stack.pop() {
            let mut element = walker.GetFirstChildElement(&parent);
            while let Ok(el) = element {
                if left == 0 {
                    return None;
                }
                left -= 1;
                let kind = el.CurrentControlType().ok()?;
                if kind == UIA_EditControlTypeId && el.CurrentClassName().is_ok_and(|s| s.to_string().contains("Omnibox")) {
                    let pattern: IUIAutomationValuePattern = el.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
                    return Page::omnibox(&pattern.CurrentValue().ok()?.to_string());
                }
                if !leaves.contains(&kind) {
                    stack.push(el.clone());
                }
                element = walker.GetNextSiblingElement(&el);
            }
        }
    }
    None
}

/// The HWND and its process must still be the same by the time the result arrives.
pub fn detached(h: isize) -> Option<(u32, Page)> {
    let w = util::hwnd(h);
    let pid = wins::pid(w);
    if wins::class(w) != CLASS || !chrome(&util::process_path(pid)?) || !wins::stays(h) {
        return None;
    }
    let page = address(h).or_else(|| {
        // Chrome may still be rebuilding the toolbar for the newly detached window.
        std::thread::sleep(Duration::from_millis(140));
        address(h)
    })?;
    (wins::pid(w) == pid).then_some((pid, page))
}

pub fn keep(page: &Page) -> Site {
    use std::fmt::Write;
    let mut target = String::new();
    for b in vault::seal(page.url.as_bytes().to_vec()) {
        let _ = write!(target, "{b:02x}");
    }
    Site { name: page.host.clone(), target }
}

/// Validate before every launch, including after a settings import.
fn read(id: &str, site: &Site) -> Option<Page> {
    let s = &site.target;
    if s.len() > 32768 || !s.is_ascii() || !s.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect::<Option<Vec<_>>>()?;
    let page = Page::parse(&String::from_utf8(vault::unseal(bytes).ok()?).ok()?)?;
    (page.id() == id && page.host == site.name).then_some(page)
}

/// Chrome forwards command lines to its existing process, so the PID returned by spawn
/// does not identify a window. Only a *new* browser window can belong to this button.
pub fn open(id: &str, site: &Site) -> Option<(isize, u32)> {
    static START: Mutex<()> = Mutex::new(());
    let page = read(id, site)?;
    let exe = program()?;
    let _guard = START.lock().ok()?;
    let before = wins::all();
    let _browser = std::process::Command::new(&exe).arg("--new-window").arg(&page.url).spawn().ok()?;
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(60));
        for w in wins::all() {
            if before.contains(&w) || wins::class(w) != CLASS || !wins::stays(util::id(w)) {
                continue;
            }
            let pid = wins::pid(w);
            if util::process_path(pid).is_some_and(|p| p.eq_ignore_ascii_case(&exe.to_string_lossy())) {
                return Some((util::id(w), pid));
            }
        }
    }
    None
}

fn cache(id: &str) -> Option<PathBuf> {
    Some(util::data_dir().join("sites").join(format!("{}.png", cache_key(id)?)))
}
pub fn cached(id: &str) -> Option<image::Pixels> {
    image::decode(&vault::read(cache(id)?).ok()?, 128).ok()
}
/// Only after a deliberate pin. No lookup service sees the site, no request ever
/// contains the URL path, fragment, cookies, or query. Nothing to poll on startup.
pub fn favicon(page: Page) -> Option<image::Pixels> {
    let id = page.id();
    if let Some(p) = cached(&id) {
        return Some(p);
    }
    let p = ["favicon.ico", "favicon.png", "apple-touch-icon.png"].into_iter().find_map(|file| {
        let bytes = web::site_icon(&format!("https://{}/{file}", page.host)).ok()?;
        image::decode_icon(&bytes).ok()
    })?;
    if let (Ok(bytes), Some(path)) = (image::png(&p), cache(&id)) {
        let _ = smooth_core::store::write_atomic(&path, &vault::seal(bytes));
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_saved_link_is_bound_to_its_button() {
        let page = Page::parse("https://example.org/a?user=private#chapter").unwrap();
        let id = page.id();
        let site = keep(&page);
        assert_eq!(site.name, "example.org");
        assert_eq!(read(&id, &site), Some(page));
        assert!(read("Chrome", &site).is_none());
        assert!(read(&id, &Site { name: "other.example".into(), ..site }).is_none());
    }
    #[test]
    fn electron_does_not_count_as_chrome() {
        assert!(!chrome("chromedriver.exe"));
        assert!(!chrome("msedge.exe"));
        assert!(!chrome("NotChrome.exe"));
        assert!(chrome(r"C:\Program Files\Google\Chrome\Application\CHROME.EXE"));
    }

    /// Opt in locally with a new, empty profile. Never inspect a personal browser window.
    #[test]
    #[ignore = "opens a temporary Chrome window"]
    fn address_of_our_own_browser_window() {
        use std::io::{Read, Write};
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/test?a=1&b=2#check", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut connection in listener.incoming().flatten() {
                let _ = connection.set_read_timeout(Some(Duration::from_millis(300)));
                let _ = connection.read(&mut [0u8; 1024]);
                let _ = connection.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\n\r\n<title>Smooth tab test</title>");
            }
        });
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").canonicalize().unwrap().join(format!("test-profile-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut browser = std::process::Command::new(program().unwrap())
            .arg(format!("--user-data-dir={}", dir.display()))
            .args(["--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--window-position=-12000,-12000", "--start-minimized", "--new-window", &url])
            .spawn()
            .unwrap();
        let start = Instant::now();
        let mut actual = None;
        while start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
            let window = wins::all().into_iter().find(|h| wins::pid(*h) == browser.id() && wins::class(*h) == CLASS && wins::title(util::id(*h)).starts_with("Smooth tab test"));
            if let Some(h) = window {
                actual = detached(util::id(h)).map(|(_, p)| p.url);
                break;
            }
        }
        for h in wins::all().into_iter().filter(|h| wins::pid(*h) == browser.id() && wins::class(*h) == CLASS) {
            wins::close(util::id(h));
        }
        for _ in 0..50 {
            if browser.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if browser.try_wait().unwrap().is_none() {
            browser.kill().unwrap();
            browser.wait().unwrap();
        }
        if dir.canonicalize().ok().as_ref() == Some(&dir) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert_eq!(actual.as_deref(), Some(url.as_str()));
    }
}
