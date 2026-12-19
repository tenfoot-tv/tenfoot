//! Count against the supervisor clock. Wall time is for display only.
use super::*;
use launcher_core::protocol::{FilesRequest, MediaRequest, PowerAction, RadioRequest};

#[derive(Default)]
pub(super) struct SleepTimer {
    deadline: Option<Millis>,
    shown: u64,
}

impl SleepTimer {
    pub(super) fn set(&mut self, now: Millis, minutes: Option<u32>) {
        if matches!(minutes, None | Some(30 | 60 | 90)) {
            self.deadline = minutes.map(|m| now.saturating_add(u64::from(m) * 60_000));
        }
    }

    fn left(&self, now: Millis) -> u64 {
        self.deadline.unwrap_or_default().saturating_sub(now)
    }

    fn expired(&mut self, now: Millis) -> bool {
        self.deadline.take_if(|at| *at <= now).is_some()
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
            self.services.media.send(MediaCommand::Control(MediaRequest::Stop));
            self.files_request(FilesRequest::Stop);
            self.radio_request(RadioRequest::Stop);
            self.input(Action::Home, now);
            if self.config.screen_only {
                if let Err(e) = self.desk.screen_off() {
                    self.log(e);
                    self.notice("The screen stayed on. Try the TV remote.");
                }
            } else {
                self.handle_ui(UiMessage::Power(PowerAction::Sleep), now);
            }
        } else if self.sleep_timer.shown != self.sleep_timer.left(now).div_ceil(60_000) {
            self.timer_status(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SleepTimer;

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
