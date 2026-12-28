//! A fake [`PhoneHand`] for tests: records what the phone remote asked for and
//! never moves the real pointer or presses a real key.

use std::sync::Mutex;

use crate::platform::{HandInput, PhoneHand};

#[derive(Default)]
pub struct FakeHand(Mutex<Vec<HandInput>>);

impl FakeHand {
    /// Everything since the last look, in order.
    pub fn take(&self) -> Vec<HandInput> {
        self.0.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default()
    }
}

impl PhoneHand for FakeHand {
    fn send(&self, input: HandInput) {
        if let Ok(mut c) = self.0.lock() {
            c.push(input);
        }
    }
}
