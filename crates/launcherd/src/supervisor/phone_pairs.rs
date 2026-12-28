//! Turning the phone remote on and off, and the phones that connect by
//! themselves: the question on the TV, the list, and when the way in is open.
use super::phone_door::Book;
use super::*;
use crate::platform::HomeAddress;
use launcher_core::protocol::{PairedPhone, PhoneAsk};
use std::sync::{Mutex, PoisonError};

/// How often the PC's address is looked at, in case the network changed.
const LOOK: Millis = 10_000;

/// The list of paired phones, read when it is first needed.
#[derive(Default)]
pub(super) struct Phones {
    book: Option<Arc<Mutex<Book>>>,
    looked: Millis,
    /// Phone remote is on (the four digits).
    session: bool,
    /// The question on the TV.
    asking: Option<u32>,
}

/// This PC's address on the home network.
fn address() -> Option<HomeAddress> {
    #[cfg(windows)]
    return crate::platform::windows::network::phone_address();
    #[cfg(not(windows))]
    None
}

/// Where paired phones may connect: only where Windows itself says that the
/// network is private.
fn door_address(at: Option<HomeAddress>) -> Option<(std::net::Ipv4Addr, u8)> {
    at.filter(|at| at.private == Some(true)).map(|at| (at.ip, at.prefix))
}

fn new_code() -> Option<String> {
    #[cfg(windows)]
    return crate::platform::windows::network::pairing_code();
    #[cfg(not(windows))]
    None
}

impl<D: Desktop> Daemon<D> {
    fn phone_book(&mut self) -> Option<Arc<Mutex<Book>>> {
        if self.phones.book.is_none() {
            match Book::open(self.opts.paths.root.join("phones.json")) {
                Ok(book) => self.phones.book = Some(Arc::new(Mutex::new(book))),
                Err(error) => self.log(format!("paired phones: {error}")),
            }
        }
        self.phones.book.clone()
    }

    /// The page with everything it shows, made when a phone may reach it.
    fn phone_page(&mut self) -> &mut phone::Remote {
        if self.phone.is_none() {
            self.phone = Some(phone::Remote::new(self.services.jobs.clone()));
            self.phone_song();
            self.phone_dress();
            self.show_phone_apps();
            self.show_phone_front();
        }
        self.phone.get_or_insert_with(|| phone::Remote::new(None))
    }

    pub(super) fn phone_remote(&mut self, on: bool) {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            self.log(format!("Laptop test: phone remote {on}"));
            return;
        }
        if let Some(phone) = &mut self.phone {
            phone.end();
        }
        self.phones.session = false;
        let (mut url, mut code) = (String::new(), String::new());
        if on {
            let at = address();
            let public = at.is_some_and(|at| at.private == Some(false));
            let started = at.filter(|_| !public).zip(new_code()).and_then(|(at, code)| {
                self.phone_page().start(at.ip, at.prefix, code.clone()).ok().map(|url| (url, code))
            });
            if let Some(started) = started {
                (url, code) = started;
                self.phones.session = true;
                // The phone can reach the page only once Windows Firewall allows
                // it: the first time, Windows asks (UAC) to add that one rule.
                #[cfg(windows)]
                crate::platform::windows::firewall::ask_for_phone_rule();
            } else if public {
                self.notice(
                    "Windows treats this network as public, so phones can't connect. If it is your home network, choose Private network in Windows Settings, Network & internet, and try again.",
                );
            } else {
                self.notice("Could not start the phone remote. Connect to your home network and try again.");
            }
        }
        self.phone_door();
        self.send(DaemonMessage::PhoneRemote { url, code });
        self.say_phones();
    }

    /// The way in for paired phones is open while there are any, and while
    /// Phone remote is on, so that one can pair. Never with the switch off.
    fn phone_door(&mut self) {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            return;
        }
        let Some(book) = self.phone_book() else { return };
        let wanted = {
            let book = book.lock().unwrap_or_else(PoisonError::into_inner);
            book.on() && (self.phones.session || !book.phones().is_empty())
        };
        let at = if wanted { door_address(address()) } else { None };
        if at.is_some() || self.phone.is_some() {
            let changed = self.phone_page().door(at, &book);
            if changed {
                self.log(format!("paired phones: {}", if at.is_some() { "listening" } else { "not listening" }));
            }
        }
        if self.phone.as_ref().is_some_and(|p| !p.open()) {
            self.phone = None;
        }
    }

    /// The launcher screen is ready: paired phones may connect again.
    pub(super) fn phones_ready(&mut self) {
        self.phones.session = false;
        self.phone_door();
        self.say_phones();
    }

    /// The network may have changed: the way in follows this PC's address.
    pub(super) fn phones_tick(&mut self, now: Millis) {
        if self.phones.book.is_some() && self.ui.is_some() && now >= self.phones.looked + LOOK {
            self.phones.looked = now;
            self.phone_door();
        }
    }

    pub(super) fn say_phones(&mut self) {
        let Some(book) = self.phone_book() else { return };
        let (on, phones) = {
            let book = book.lock().unwrap_or_else(PoisonError::into_inner);
            let phones = book.phones().iter().map(|p| PairedPhone { id: p.id.clone(), name: p.name.clone() });
            (book.on(), phones.collect())
        };
        self.send(DaemonMessage::PhonePaired { on, listening: self.phone.is_some(), phones });
    }

    pub(super) fn phone_ask(&mut self, ask: PhoneAsk) {
        self.phones.asking = Some(ask.id);
        self.send(DaemonMessage::PhoneAsk { ask: Some(ask) });
    }

    /// A question is over; a newer one stays on the TV.
    pub(super) fn phone_asked(&mut self, id: u32) {
        if self.phones.asking == Some(id) {
            self.phones.asking = None;
            self.send(DaemonMessage::PhoneAsk { ask: None });
        }
        self.phone_door();
        self.say_phones();
    }

    pub(super) fn phone_answer(&mut self, id: u32, allow: bool) {
        if let Some(phone) = &self.phone {
            phone.answer(id, allow);
        }
    }

    pub(super) fn phone_forget(&mut self, id: &str) {
        self.phones_change(|book| book.forget(id));
    }

    pub(super) fn phones_by_themselves(&mut self, on: bool) {
        self.phones_change(|book| book.set_on(on));
    }

    fn phones_change(&mut self, change: impl FnOnce(&mut Book) -> std::io::Result<()>) {
        let Some(book) = self.phone_book() else { return };
        let saved = change(&mut book.lock().unwrap_or_else(PoisonError::into_inner));
        if let Err(error) = saved {
            self.log(format!("paired phones: {error}"));
            self.notice("Could not save the list of phones. Check that the disk is not full and try again.");
        }
        self.phone_door();
        self.say_phones();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_phones_connect_only_where_windows_says_private() {
        let at = |private| Some(HomeAddress { ip: std::net::Ipv4Addr::new(192, 168, 1, 20), prefix: 24, private });
        assert!(door_address(at(Some(true))).is_some());
        for other in [at(Some(false)), at(None), None] {
            assert!(door_address(other).is_none(), "{other:?}");
        }
    }
}
