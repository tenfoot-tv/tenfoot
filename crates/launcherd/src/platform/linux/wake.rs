//! Home after wake: the system's sign-in service (logind) says when the
//! computer goes to sleep and when it is back.

use std::sync::atomic::{AtomicBool, Ordering};

use zbus::blocking::{Connection, Proxy};

static RESUMED: AtomicBool = AtomicBool::new(false);

/// Listens for the rest of the daemon's life.
pub fn listen() {
    let started = std::thread::Builder::new().name("wake".into()).spawn(|| {
        let mut listened = false;
        loop {
            // Ends only with its connection to the system bus.
            if let Err(e) = follow(&mut listened)
                && !listened
            {
                let what = format!("wake notifications ({e})");
                eprintln!("{}", crate::supervisor::missing_line(&what, "press Home after waking"));
                return;
            }
            std::thread::sleep(super::BUS_AGAIN);
        }
    });
    if let Err(e) = started {
        eprintln!("launcherd: could not start the wake thread: {e}");
    }
}

/// `listened` turns true once the signals are asked for.
fn follow(listened: &mut bool) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let logind =
        Proxy::new(&bus, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager")?;
    let signals = logind.receive_signal("PrepareForSleep")?;
    *listened = true;
    for signal in signals {
        // True: about to sleep. False: back.
        note(signal.body().deserialize()?);
    }
    Ok(())
}

fn note(going_to_sleep: bool) {
    if !going_to_sleep {
        RESUMED.store(true, Ordering::Release);
    }
}

pub fn take() -> bool {
    RESUMED.swap(false, Ordering::AcqRel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_coming_back_counts_and_only_once() {
        note(true);
        assert!(!take());
        note(false);
        assert!(take());
        assert!(!take());
    }
}
