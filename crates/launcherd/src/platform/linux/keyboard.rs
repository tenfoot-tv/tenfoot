//! `SystemKeyboard` for Linux: Onboard, the on-screen keyboard most desktops
//! can install. Tenfoot's own keyboard needs none of this.

use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};

use crate::platform::SystemKeyboard;

const NONE: &str = "This computer has no on-screen keyboard Tenfoot can open. Install Onboard, or choose Tenfoot’s \
keyboard in Settings.";

#[derive(Default)]
pub struct LinuxSystemKeyboard(Mutex<Option<Child>>);

impl SystemKeyboard for LinuxSystemKeyboard {
    fn show(&self) -> Result<(), String> {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if shown.as_mut().is_some_and(|k| matches!(k.try_wait(), Ok(None))) {
            return Ok(());
        }
        let mut command = Command::new("onboard");
        let command = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        *shown = Some(command.spawn().map_err(|_| NONE)?);
        Ok(())
    }

    fn hide(&self) -> Result<(), String> {
        if let Some(mut keyboard) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = keyboard.kill();
            let _ = keyboard.wait();
        }
        Ok(())
    }
}
