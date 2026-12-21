//! A process-lifetime registration. The callback never touches the desktop.
#![allow(unsafe_code)] // PowrProf callback registration.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

static RESUMED: AtomicBool = AtomicBool::new(false);

#[repr(C)]
struct Subscription {
    callback: extern "system" fn(*mut c_void, u32, *mut c_void) -> u32,
    context: *mut c_void,
}

extern "system" fn event(_: *mut c_void, kind: u32, _: *mut c_void) -> u32 {
    const PBT_APMRESUMEAUTOMATIC: u32 = 18;
    if kind == PBT_APMRESUMEAUTOMATIC {
        RESUMED.store(true, Ordering::Release);
    }
    0
}

pub fn listen() {
    #[link(name = "PowrProf")]
    unsafe extern "system" {
        fn PowerRegisterSuspendResumeNotification(
            flags: u32,
            recipient: *const Subscription,
            registration: *mut *mut c_void,
        ) -> u32;
    }
    let mut handle = std::ptr::null_mut();
    let sub = Subscription { callback: event, context: std::ptr::null_mut() };
    // SAFETY: DEVICE_NOTIFY_CALLBACK receives the C subscription for this call.
    // The function and atomic live for the entire daemon process. No context is borrowed.
    let status = unsafe { PowerRegisterSuspendResumeNotification(2, &sub, &mut handle) };
    if status != 0 {
        eprintln!("MISSING: Windows wake notifications ({status})  How to fix: press Home after waking.");
    }
}

pub fn take() -> bool {
    RESUMED.swap(false, Ordering::AcqRel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_automatic_resume_counts_and_is_consumed_once() {
        let send = |kind| event(std::ptr::null_mut(), kind, std::ptr::null_mut());
        send(4);
        assert!(!take());
        send(18);
        send(7);
        assert!(take());
        assert!(!take());
    }
}
