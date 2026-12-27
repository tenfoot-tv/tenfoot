//! Downloads for icon discovery (plan §4.2: reqwest with rustls, 15-second
//! timeout). Every download has a size cap; only http and https are fetched.

use std::io::Read;
use std::time::Duration;

/// The page itself.
pub const PAGE_LIMIT: usize = 2 * 1024 * 1024;
/// A web app manifest.
pub const MANIFEST_LIMIT: usize = 512 * 1024;
/// One icon picture.
pub const IMAGE_LIMIT: usize = 5 * 1024 * 1024;
/// Plan §4.2.
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// How icon downloads introduce themselves: as an ordinary desktop browser.
/// Some sites answer an unknown browser name with an "upgrade your browser"
/// page that has no app icon on it (YouTube Music did, with `TV-Launcher/`).
pub const BROWSER_NAME: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// A finished download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// The address after redirects (relative links resolve against it).
    pub final_url: String,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Downloads one address, refusing bodies over `max_bytes`. The tests use a
/// fake that serves fixtures; the daemon uses `HttpFetcher`.
pub trait Fetcher {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Fetched, String>;
}

/// The real network client.
#[cfg(not(target_arch = "wasm32"))]
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpFetcher {
    pub fn new() -> Result<HttpFetcher, String> {
        // reqwest is built without a crypto provider (no aws-lc build step);
        // install ring once. A second install fails harmlessly. rustls marks
        // ring's provider deprecated only for lacking post-quantum key exchange,
        // which icon downloads do not need.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::blocking::Client::builder();
        #[cfg(target_os = "android")]
        let client = client.tls_certs_only(
            crate::android::certificates().iter().filter_map(|c| reqwest::Certificate::from_pem(c).ok()),
        );
        let client = client
            .timeout(TIMEOUT)
            .connect_timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::limited(5))
            .user_agent(BROWSER_NAME)
            .build()
            .map_err(|e| format!("the network client could not start ({e})"))?;
        Ok(HttpFetcher { client })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Fetcher for HttpFetcher {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Fetched, String> {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(format!("{url} is not a web address"));
        }
        let response = self.client.get(url).send().map_err(|e| format!("{url} could not be reached ({e})"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("{url} answered {status}"));
        }
        if response.content_length().is_some_and(|n| n > max_bytes as u64) {
            return Err(format!("{url} is too large"));
        }
        let final_url = response.url().to_string();
        let header = |name| {
            response.headers().get(name).and_then(|v: &reqwest::header::HeaderValue| v.to_str().ok()).map(str::to_owned)
        };
        let content_type = header(reqwest::header::CONTENT_TYPE);
        let encoding = header(reqwest::header::CONTENT_ENCODING);
        let body = read_body(encoding.as_deref(), response, max_bytes).map_err(|e| format!("{url}: {e}"))?;
        Ok(Fetched { final_url, content_type, body })
    }
}

/// Reads a body sent with `encoding` (the Content-Encoding header). Some
/// servers gzip a reply that never asked for it (Spotify's manifest), so a
/// gzip body is unpacked here; the cap applies to the unpacked bytes.
pub fn read_body(encoding: Option<&str>, reader: impl Read, max_bytes: usize) -> Result<Vec<u8>, String> {
    match encoding.map(str::trim) {
        Some(e) if e.eq_ignore_ascii_case("gzip") || e.eq_ignore_ascii_case("x-gzip") => {
            read_capped(flate2::read::GzDecoder::new(reader), max_bytes)
        }
        _ => read_capped(reader, max_bytes),
    }
}

/// Reads at most `max_bytes`; a longer body is an error, not a cut-off picture.
pub fn read_capped(reader: impl Read, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    reader.take(max_bytes as u64 + 1).read_to_end(&mut body).map_err(|e| format!("the download stopped ({e})"))?;
    if body.len() > max_bytes {
        return Err("the download is too large".into());
    }
    Ok(body)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn downloads_introduce_themselves_as_an_ordinary_browser() {
        // Sites that sniff the browser name hide their app icons from
        // anything they do not recognise.
        assert!(BROWSER_NAME.contains("Chrome/") && BROWSER_NAME.contains("Safari/"));
        assert!(!BROWSER_NAME.to_ascii_lowercase().contains("launcher"));
    }

    /// Serves fixtures by address and records every request, in order.
    #[derive(Default)]
    pub(crate) struct FakeFetcher {
        pub pages: HashMap<String, Vec<u8>>,
        pub redirects: HashMap<String, String>,
        pub asked: RefCell<Vec<String>>,
    }

    impl FakeFetcher {
        pub(crate) fn serve(mut self, url: &str, body: impl Into<Vec<u8>>) -> FakeFetcher {
            self.pages.insert(url.into(), body.into());
            self
        }
        pub(crate) fn redirect(mut self, from: &str, to: &str) -> FakeFetcher {
            self.redirects.insert(from.into(), to.into());
            self
        }
    }

    impl Fetcher for FakeFetcher {
        fn get(&self, url: &str, max_bytes: usize) -> Result<Fetched, String> {
            self.asked.borrow_mut().push(url.to_owned());
            let target = self.redirects.get(url).cloned().unwrap_or_else(|| url.to_owned());
            let body = self.pages.get(&target).ok_or_else(|| format!("{url} answered 404"))?;
            let body = read_capped(body.as_slice(), max_bytes)?;
            Ok(Fetched { final_url: target, content_type: None, body })
        }
    }

    #[test]
    fn size_cap_is_exact() {
        assert_eq!(read_capped(&b"12345"[..], 5).unwrap().len(), 5);
        assert!(read_capped(&b"123456"[..], 5).is_err());
    }

    /// Spotify's CDN sends its manifest gzip-compressed even unasked
    /// (owner, 13 December: Spotify's tile fell back to a 32 px favicon).
    #[test]
    fn a_gzip_body_is_unpacked_and_capped_unpacked() {
        use std::io::Write;
        let gzip = |plain: &[u8]| {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(plain).unwrap();
            e.finish().unwrap()
        };
        let manifest = br#"{"icons":[{"src":"/512.png","sizes":"512x512"}]}"#;
        assert_eq!(read_body(Some("gzip"), gzip(manifest).as_slice(), 1024).unwrap(), manifest);
        assert_eq!(read_body(Some("GZIP"), gzip(manifest).as_slice(), 1024).unwrap(), manifest);
        assert_eq!(read_body(None, &manifest[..], 1024).unwrap(), manifest);
        // A small download that unpacks past the cap is refused.
        assert!(read_body(Some("gzip"), gzip(&[b'a'; 4096]).as_slice(), 1024).is_err());
        assert!(read_body(Some("gzip"), &b"not gzip"[..], 1024).is_err());
    }

    #[test]
    fn real_client_refuses_other_schemes_without_network() {
        let fetcher = HttpFetcher::new().unwrap();
        assert!(fetcher.get("file:///c:/windows/win.ini", 10).is_err());
        assert!(fetcher.get("javascript:alert(1)", 10).is_err());
    }
}
