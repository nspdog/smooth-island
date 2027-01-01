//! A web page pinned to the bar. Neither its title nor its URL is an application id:
//! those end up in the screen-time history.
use serde::{Deserialize, Serialize};

const PREFIX: &str = "smooth-site:";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Site {
    /// Just the host. A path or query can have private information in it.
    pub name: String,
    /// The full address, sealed in the same way as the stash.
    pub target: String,
}

#[derive(Debug, PartialEq)]
pub struct Page {
    pub url: String,
    pub host: String,
}

/// A separate namespace keeps ordinary Chrome windows and browser profiles apart from pinned pages.
pub fn is_site(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// Also used to name a cache file. Only our own keys are file names.
pub fn cache_key(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX).filter(|k| k.len() == 16 && k.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn authority(s: &str) -> Option<String> {
    let (host, rest) = if s.starts_with('[') {
        let (ip, rest) = s.strip_prefix('[')?.split_once(']')?;
        ip.parse::<std::net::Ipv6Addr>().ok()?;
        (&s[..ip.len() + 2], rest)
    } else {
        let host = s.split(':').next()?;
        if host.trim_end_matches('.').split('.').any(|p| p.is_empty() || p.starts_with('-') || p.ends_with('-') || !p.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))) {
            return None;
        }
        (host, &s[host.len()..])
    };
    if !rest.is_empty() {
        let port = rest.strip_prefix(':')?;
        if !port.bytes().all(|b| b.is_ascii_digit()) || port.parse::<u16>().ok()? == 0 {
            return None;
        }
    }
    (host.len() <= 253).then(|| s.to_lowercase())
}

impl Page {
    /// Addresses from OLE or from settings must have their scheme. Only Chrome's omnibox may omit it.
    pub fn parse(text: &str) -> Option<Page> {
        let text = text.trim();
        if text.len() > 8192 || text.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\' | '<' | '>')) {
            return None;
        }
        let (scheme, rest) = text.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "https" | "http") {
            return None;
        }
        let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let host = authority(&rest[..at])?;
        let tail = &rest[at..];
        let slash = if tail.starts_with('/') { "" } else { "/" };
        Some(Page { url: format!("{scheme}://{host}{slash}{tail}"), host })
    }

    pub fn omnibox(value: &str) -> Option<Page> {
        let value = value.trim();
        if value.contains("://") {
            return Self::parse(value);
        }
        // Chrome may elide the scheme. Use HTTPS for public addresses. Local development
        // servers and explicit port 80 usually use HTTP, even on a secure localhost origin.
        let mut page = Self::parse(&format!("https://{value}"))?;
        let host = page.host.split(':').next()?;
        let local = host == "localhost" || host.ends_with(".localhost") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()) || page.host.starts_with("[::1]");
        if page.host.ends_with(":80") || local && !page.host.ends_with(":443") {
            page.url.replace_range(..5, "http");
        }
        (local || page.host.contains('.') || page.host.starts_with('[')).then_some(page)
    }

    pub fn id(&self) -> String {
        let hash = self.url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        format!("{PREFIX}{hash:016x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_web_address_can_be_pinned() {
        for bad in [
            "javascript:alert(1)",
            "file:///C:/test",
            "chrome://settings",
            "https:///empty",
            "--new-window",
            "http://login:password@site.com",
            "https://127.0.0.1:65536",
            "https://example.com/\" --disable-security",
            "https://example.org\\@bad",
            "https://example.com/\nhttps://second.com/",
            "http://-test",
            "https://bad..com",
            "https://example/\0",
        ] {
            assert!(Page::parse(bad).is_none(), "{bad:?}");
        }
        assert_eq!(Page::parse("HTTPS://пример.рф:443/путь?a=1&b=2#часть").unwrap().url, "https://пример.рф:443/путь?a=1&b=2#часть");
        assert_eq!(Page::parse("http://[::1]:8040?x").unwrap().url, "http://[::1]:8040/?x");
    }
    #[test]
    fn only_a_browser_may_have_hidden_the_scheme() {
        assert!(Page::parse("example.org").is_none());
        assert_eq!(Page::omnibox("EXAMPLE.org"), Page::parse("https://example.org/"));
        assert_eq!(Page::omnibox("localhost:5000/path"), Page::parse("http://localhost:5000/path"));
        assert_eq!(Page::omnibox("localhost:443/path"), Page::parse("https://localhost:443/path"));
        assert_eq!(Page::omnibox("http://www.example.org/page"), Page::parse("http://www.example.org/page"));
        assert!(Page::omnibox("some search words").is_none());
        assert!(Page::omnibox("data:text/html,test").is_none());
        assert!(Page::omnibox("about:blank").is_none());
    }
    #[test]
    fn same_address_moves_the_pin_but_two_pages_get_two_buttons() {
        let id = |s: &str| Page::parse(s).unwrap().id();
        let a = id("https://example.org");
        assert_eq!(a, id("https://EXAMPLE.ORG/"));
        assert_ne!(a, id("https://example.org/a"));
        assert!(cache_key(&a).is_some());
        assert!(cache_key("smooth-site:../../secrets.txt").is_none());
        assert!(cache_key("Chrome").is_none());
        let mut order = vec!["Chrome".into(), a.clone(), "Notes".into()];
        crate::tasks::put(&mut order, std::slice::from_ref(&a), Some("Notes"));
        assert_eq!(order, ["Chrome", "Notes", &a]);
        assert_eq!(crate::tasks::mend_pin(&a, &[], &[("Chrome", "chrome.exe")], &[]), a);
    }

    #[test]
    fn a_saved_page_follows_the_bar_and_start_pins() {
        let mut cfg = crate::config::Config::default();
        let id = Page::parse("https://example.org").unwrap().id();
        cfg.bar.sites.insert(id.clone(), Site { name: "example.org".into(), target: "sealed".into() });
        cfg.bar.pins = Some(vec!["Chrome".into(), id.clone()]);
        let mut saved = crate::config::Config::parse(&toml::to_string_pretty(&cfg).unwrap());
        assert_eq!(saved.bar.sites, cfg.bar.sites);
        assert_eq!(saved.bar.pins, cfg.bar.pins);
        saved.bar.pins = Some(vec!["Chrome".into()]);
        saved.bar.start_pins.get_or_insert_default().set_pin(&id, true);
        saved.repair();
        assert_eq!(saved.bar.sites, cfg.bar.sites);
        saved.bar.start_pins = None;
        saved.repair();
        assert!(saved.bar.sites.is_empty());
    }
}
