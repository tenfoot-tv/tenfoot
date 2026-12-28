//! Phones that connect by themselves (0.4.0). A phone is allowed once, on the
//! TV; from then on it is let in by a key of its own over an encrypted
//! connection. This file keeps the list, the TV's own certificate and the
//! pairing talk; `phone.rs` has the listener and the page.
//!
//! Pairing, one line each over TLS (the phone does not know the certificate yet):
//!
//! ```text
//! phone: PAIR 1 <the 4 digits on the TV> <the phone's name>
//! TV:    <SHA-256 of its random number>
//! phone: <its random number>
//! TV:    <the random number>          both now show the same six digits
//! phone: YES                          its owner says the TV shows them too
//! TV:    OK <the phone's key> <the PC's name>   and someone pressed Allow there
//! ```
//!
//! The six digits come from both numbers and the certificate, and the TV fixes
//! its number before it hears the phone's: someone in between would have to
//! guess them, one time in a million, and is seen when they differ. No phone
//! gets a key before both people said yes, and the TV takes no presses from
//! phones while it asks (`Remote::poll`). The phone
//! keeps the certificate's fingerprint and speaks to no other afterwards.
use super::phone::{ASK, Wire};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, BufRead, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Where phones look for the TV: the first free one is used.
pub(super) const PORTS: std::ops::RangeInclusive<u16> = 47811..=47815;
const MOST: usize = 16;

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    digits.chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok()).collect()
}

/// The cryptography rustls uses. It marks ring deprecated only for lacking
/// post-quantum key exchange, which a remote on the home network does without.
#[allow(deprecated)]
pub(super) fn ring() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn random() -> io::Result<[u8; 32]> {
    let mut bytes = [0; 32];
    ring().secure_random.fill(&mut bytes).map_err(|_| io::Error::other("no random numbers"))?;
    Ok(bytes)
}

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut sha = Sha256::new();
    for part in parts {
        sha.update(part);
    }
    sha.finalize().into()
}

/// One phone the TV lets in. The key itself is on the phone only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Paired {
    pub id: String,
    pub name: String,
    /// SHA-256 of the phone's key.
    key: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    /// Paired phones may connect by themselves.
    on: bool,
    certificate: String,
    private_key: String,
    phones: Vec<Paired>,
}

/// `phones.json`: who may connect, and the TV's certificate. Not in backups.
pub(super) struct Book {
    path: PathBuf,
    saved: Saved,
}

impl Book {
    /// The saved list; a new certificate and no phones when there is none to
    /// read, so a damaged file lets nobody in.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let saved = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<Saved>(&bytes).ok(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            // In use for a moment: a new list would replace the phones in it.
            Err(error) => return Err(error),
        };
        if let Some(book) = saved.map(|saved| Self { path: path.clone(), saved })
            && book.tls().is_ok()
        {
            return Ok(book);
        }
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(io::Error::other)?;
        let certificate = rcgen::CertificateParams::new(vec!["tenfoot.local".into()])
            .and_then(|p| p.self_signed(&key))
            .map_err(io::Error::other)?;
        let saved = Saved {
            on: true,
            certificate: hex(certificate.der()),
            private_key: hex(&key.serialize_der()),
            phones: vec![],
        };
        Ok(Self { path, saved })
    }

    fn save(&self) -> io::Result<()> {
        launcher_core::config::write_json(&self.path, &self.saved)
    }

    pub fn tls(&self) -> io::Result<Arc<ServerConfig>> {
        let bad = || io::Error::other("phones.json: the certificate cannot be read");
        let certificate = CertificateDer::from(unhex(&self.saved.certificate).ok_or_else(bad)?);
        let key = PrivatePkcs8KeyDer::from(unhex(&self.saved.private_key).ok_or_else(bad)?);
        let provider = Arc::new(ring());
        ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .and_then(|b| b.with_no_client_auth().with_single_cert(vec![certificate], key.into()))
            .map(Arc::new)
            .map_err(io::Error::other)
    }

    fn fingerprint(&self) -> [u8; 32] {
        hash(&[&unhex(&self.saved.certificate).unwrap_or_default()])
    }

    pub fn on(&self) -> bool {
        self.saved.on
    }

    pub fn phones(&self) -> &[Paired] {
        &self.saved.phones
    }

    pub fn set_on(&mut self, on: bool) -> io::Result<()> {
        let old = std::mem::replace(&mut self.saved.on, on);
        self.save().inspect_err(|_| self.saved.on = old)
    }

    /// The phone this key belongs to. Hashes are compared, so the time it takes
    /// says nothing about a key.
    pub fn find(&self, key: &str) -> Option<&Paired> {
        let key = hex(&hash(&[key.as_bytes()]));
        self.saved.phones.iter().find(|p| self.saved.on && p.key == key)
    }

    /// Lets a phone in from now on; its key.
    fn allow(&mut self, name: &str) -> io::Result<String> {
        if !self.saved.on || self.saved.phones.len() >= MOST {
            return Err(io::Error::other("switched off, or too many phones"));
        }
        let key = hex(&random()?);
        let id = hex(&random()?[..8]);
        self.saved.phones.push(Paired { id, name: name.into(), key: hex(&hash(&[key.as_bytes()])) });
        self.save().inspect_err(|_| {
            self.saved.phones.pop();
        })?;
        Ok(key)
    }

    /// Out at once, also when the file cannot be saved.
    pub fn forget(&mut self, id: &str) -> io::Result<()> {
        self.saved.phones.retain(|p| p.id != id);
        self.save()
    }
}

/// A phone's name as the TV shows it.
fn plain(name: &str) -> String {
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || " -_.,'()+".contains(*c)).take(32).collect();
    let name = name.trim();
    if name.is_empty() { "Phone".into() } else { name.into() }
}

/// The six digits both screens show.
fn digits(certificate: &[u8; 32], phone: &[u8; 32], tv: &[u8; 32]) -> String {
    let sum = hash(&[b"tenfoot pair 1", certificate, phone, tv]);
    let number = u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]) % 1_000_000;
    format!("{:03} {:03}", number / 1000, number % 1000)
}

fn read_line(from: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    from.take(200).read_line(&mut line)?;
    match line.strip_suffix('\n') {
        Some(line) => Ok(line.into()),
        None => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// The pairing talk. `code` says whether the four digits are the TV's;
/// `ask` shows the question there and waits for the answer. True once paired.
pub(super) fn pair(
    line: &mut (impl BufRead + Wire),
    book: &std::sync::Mutex<Book>,
    pc: &str,
    code: impl FnOnce(&str) -> bool,
    ask: impl FnOnce(&str, &str) -> bool,
) -> io::Result<bool> {
    let lock = || book.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let hello = read_line(line)?;
    let mut words = hello.splitn(4, ' ');
    let known = words.next() == Some("PAIR") && words.next() == Some("1");
    if !known || !code(words.next().unwrap_or_default()) {
        line.write_all(b"CODE\n")?;
        line.flush()?;
        return Ok(false);
    }
    let name = plain(words.next().unwrap_or_default());
    let tv = random()?;
    writeln!(line, "{}", hex(&hash(&[&tv])))?;
    line.flush()?;
    let Some(phone) = unhex(&read_line(line)?).and_then(|b| <[u8; 32]>::try_from(b).ok()) else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    writeln!(line, "{}", hex(&tv))?;
    line.flush()?;
    let number = digits(&lock().fingerprint(), &phone, &tv);
    let agreed = ask(&name, &number) && {
        // Its owner may still be comparing the two numbers.
        line.until(Instant::now() + ASK);
        read_line(line)? == "YES"
    };
    let key = if agreed { lock().allow(&name).ok() } else { None };
    let Some(key) = key else {
        line.write_all(b"NO\n")?;
        line.flush()?;
        return Ok(false);
    };
    let told = writeln!(line, "OK {key} {}", plain(pc)).and_then(|()| line.flush());
    if let Err(gone) = told {
        // The phone never heard its key: nobody has it.
        let id = lock().find(&key).map(|p| p.id.clone());
        if let Some(id) = id {
            let _ = lock().forget(&id);
        }
        return Err(gone);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::Write;
    use std::sync::Mutex;

    fn book(name: &str) -> Mutex<Book> {
        let path = std::env::temp_dir().join(format!("tenfoot-phones-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Mutex::new(Book::open(path).expect("a book"))
    }

    /// The phone's side, its lines ready beforehand.
    struct Line(io::Cursor<Vec<u8>>, Vec<u8>, bool);
    impl Read for Line {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.0.read(b)
        }
    }
    impl BufRead for Line {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            self.0.fill_buf()
        }
        fn consume(&mut self, n: usize) {
            self.0.consume(n);
        }
    }
    impl Wire for Line {
        fn until(&mut self, _: Instant) {}
        fn more(&mut self) -> bool {
            true
        }
    }
    impl Write for Line {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.2 && b.starts_with(b"OK") {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.1.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn talk(book: &Mutex<Book>, hello: &str, allow: bool, hangs_up: bool) -> (VecDeque<String>, Option<String>) {
        talk_and(book, hello, "YES\n", allow, hangs_up)
    }

    /// `same`: what its owner says of the number on the TV.
    fn talk_and(
        book: &Mutex<Book>,
        hello: &str,
        same: &str,
        allow: bool,
        hangs_up: bool,
    ) -> (VecDeque<String>, Option<String>) {
        let phone = [7; 32];
        let said = format!("{hello}\n{}\n{same}", hex(&phone)).into_bytes();
        let mut line = Line(io::Cursor::new(said), vec![], hangs_up);
        let mut shown = None;
        let _ = pair(
            &mut line,
            book,
            "Den TV",
            |c| c == "0341",
            |name, number| {
                shown = Some(format!("{name}|{number}"));
                allow
            },
        );
        (String::from_utf8(line.1).expect("text").lines().map(String::from).collect(), shown)
    }

    #[test]
    fn a_phone_is_let_in_once_someone_allows_it() {
        let book = book("allow");
        let (mut said, shown) = talk(&book, "PAIR 1 0341 Pixel 9 <b>", true, false);
        let (promise, tv) = (said.pop_front().expect("a promise"), said.pop_front().expect("a number"));
        let tv = <[u8; 32]>::try_from(unhex(&tv).expect("hex")).expect("32 bytes");
        assert_eq!(promise, hex(&hash(&[&tv])), "fixed before the phone spoke");
        let print = book.lock().expect("a book").fingerprint();
        assert_eq!(shown, Some(format!("Pixel 9 b|{}", digits(&print, &[7; 32], &tv))));
        let last = said.pop_front().expect("an answer");
        let key = last.strip_prefix("OK ").and_then(|l| l.split(' ').next()).expect("a key").to_string();
        assert!(last.ends_with(" Den TV") && key.len() == 64);

        // Kept over a restart, without the key itself; forgotten at once.
        let path = book.lock().expect("a book").path.clone();
        assert!(!std::fs::read_to_string(&path).expect("saved").contains(&key));
        let mut again = Book::open(path.clone()).expect("read again");
        assert_eq!(again.fingerprint(), print);
        let id = again.find(&key).expect("known").id.clone();
        assert!(again.find(&key.to_uppercase()).is_none() && again.find("").is_none());
        again.set_on(false).expect("saved");
        assert!(again.find(&key).is_none(), "the switch keeps every phone out");
        again.set_on(true).expect("saved");
        assert!(again.find(&key).is_some(), "and forgets none");
        again.forget(&id).expect("saved");
        assert!(again.find(&key).is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn nobody_is_let_in_without_the_code_the_answer_or_the_key() {
        let book = book("refuse");
        for hello in ["PAIR 1 9999 Phone", "PAIR 2 0341 Phone", "PAIR", "GET / HTTP/1.1"] {
            let (said, shown) = talk(&book, hello, true, false);
            assert_eq!((said, shown), (VecDeque::from(["CODE".to_string()]), None), "{hello}");
        }
        assert_eq!(talk(&book, "PAIR 1 0341 Phone", false, false).0.back().map(String::as_str), Some("NO"));
        // The TV said yes, but the phone's owner saw another number, or left.
        for same in ["NO\n", "", "YES"] {
            let (said, _) = talk_and(&book, "PAIR 1 0341 Phone", same, true, false);
            assert!(!said.iter().any(|l| l.starts_with("OK")), "{same:?}");
        }
        book.lock().expect("a book").set_on(false).expect("saved");
        assert_eq!(talk(&book, "PAIR 1 0341 Phone", true, false).0.back().map(String::as_str), Some("NO"));
        book.lock().expect("a book").set_on(true).expect("saved");
        talk(&book, "PAIR 1 0341 Phone", true, true);
        assert!(book.lock().expect("a book").phones().is_empty(), "a phone that never heard its key");
    }

    #[test]
    fn a_damaged_list_lets_nobody_in_and_the_digits_follow_every_part() {
        let path = std::env::temp_dir().join(format!("tenfoot-phones-bad-{}.json", std::process::id()));
        std::fs::write(&path, b"{\"on\":true,\"certificate\":\"zz\",\"privateKey\":\"\",\"phones\":[]}")
            .expect("written");
        assert!(Book::open(path.clone()).expect("a new one").phones().is_empty());
        let _ = std::fs::remove_file(path);
        let known = digits(&[1; 32], &[2; 32], &[3; 32]);
        assert_eq!(known, "158 368", "the same as in the Android app's DoorTest");
        for other in [([9; 32], [2; 32], [3; 32]), ([1; 32], [9; 32], [3; 32]), ([1; 32], [2; 32], [9; 32])] {
            assert_ne!(digits(&other.0, &other.1, &other.2), known);
        }
    }
}
