//! Count against the supervisor clock. Wall time is for display only.
use super::*;
use launcher_core::protocol::{FilesRequest, PowerAction, RadioRequest};

#[derive(Default)]
pub(super) struct SleepTimer {
    deadline: Option<Millis>,
    shown: u64,
    /// Home can take several supervisor passes while an app closes.
    returning_since: Option<Millis>,
}

impl SleepTimer {
    pub(super) fn set(&mut self, now: Millis, minutes: Option<u32>) {
        if matches!(minutes, None | Some(30 | 60 | 90)) {
            self.returning_since = None;
            self.deadline = minutes.map(|m| now.saturating_add(u64::from(m) * 60_000));
        }
    }

    fn left(&self, now: Millis) -> u64 {
        self.deadline.unwrap_or_default().saturating_sub(now)
    }

    fn expired(&mut self, now: Millis) -> bool {
        self.deadline.take_if(|at| *at <= now).is_some()
    }

    fn ready(&mut self, now: Millis, home: bool) -> Result<bool, ()> {
        let Some(since) = self.returning_since else { return Ok(false) };
        if now.saturating_sub(since) > 10_000 {
            self.returning_since = None;
            return Err(());
        }
        if !home || now == since {
            return Ok(false);
        }
        self.returning_since = None;
        Ok(true)
    }
}

impl<D: Desktop> Daemon<D> {
    pub(super) fn timer_status(&mut self, now: Millis) {
        let left = self.sleep_timer.left(now);
        self.sleep_timer.shown = left.div_ceil(60_000);
        let ends_at = (left > 0).then(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
                + left.div_ceil(1000)
        });
        self.send(DaemonMessage::SleepTimer { ends_at });
    }

    pub(super) fn timer_tick(&mut self, now: Millis) {
        if self.sleep_timer.expired(now) {
            self.timer_status(now);
            if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
                self.log("Laptop test: sleep timer ended");
                return;
            }
            self.services.media.send(MediaCommand::StopForSleep);
            self.files_request(FilesRequest::Stop);
            self.radio_request(RadioRequest::Stop);
            self.sleep_timer.returning_since = Some(now);
            self.return_to_home(now);
            return;
        }
        match self.sleep_timer.ready(now, *self.session.state() == State::Home) {
            Err(()) => self.notice("Tenfoot could not get back Home. Close the app and set the timer again."),
            Ok(false) => {
                if self.sleep_timer.shown != self.sleep_timer.left(now).div_ceil(60_000) {
                    self.timer_status(now);
                }
            }
            Ok(true) => {
                if self.config.screen_only {
                    if let Err(e) = self.desk.screen_off() {
                        self.log(e);
                        self.notice("The screen stayed on. Try the TV remote.");
                    }
                } else {
                    self.handle_ui(UiMessage::Power(PowerAction::Sleep), now);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SleepTimer;

    #[test]
    fn waits_for_home_and_never_fires_late_or_after_cancel() {
        let mut t = SleepTimer { returning_since: Some(1), ..Default::default() };
        assert_eq!(t.ready(1, true), Ok(false));
        assert_eq!(t.ready(501, false), Ok(false));
        assert_eq!(t.ready(1001, true), Ok(true));
        assert_eq!(t.ready(1501, true), Ok(false));
        t.returning_since = Some(2000);
        t.set(2010, None);
        assert_eq!(t.ready(2500, true), Ok(false));
        t.returning_since = Some(3000);
        assert_eq!(t.ready(13001, true), Err(()));
        assert_eq!(t.ready(13501, true), Ok(false));
    }

    #[test]
    fn cancelled_on_the_last_tick_never_requests_sleep() {
        let mut t = SleepTimer::default();
        t.set(0, Some(30));
        assert_eq!(t.left(1_799_999), 1);
        t.set(1_799_999, None);
        assert_eq!(t.left(1_800_000), 0);
        assert!(!t.expired(1_800_000));
        assert_eq!(t.ready(1_800_500, true), Ok(false));
        t.set(1_800_500, Some(60));
        assert_eq!(t.left(1_800_500), 3_600_000);
    }

    #[test]
    fn replace_cancel_and_fire_once() {
        let mut t = SleepTimer::default();
        t.set(0, Some(30));
        t.set(10, Some(90));
        assert!(!t.expired(1_800_000));
        t.set(20, None);
        assert!(!t.expired(u64::MAX));
        t.set(0, Some(1));
        assert!(!t.expired(60_000));
        t.set(1, Some(60));
        assert!(!t.expired(3_600_000));
        assert!(t.expired(3_600_001));
        assert!(!t.expired(3_600_002));
    }
}
