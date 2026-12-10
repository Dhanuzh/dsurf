//! Desktop-wide launcher: Ctrl+Shift+Space anywhere brings dsurf to the
//! front with the command bar open (tabs, history, bookmarks, commands).
//!
//! Windows registers a system hotkey on a small thread with its own message
//! queue. Other platforms have no portable global hotkey API; there the
//! shortcut works while dsurf has focus (Settings › Keyboard Shortcuts).

/// Start listening for the hotkey (once). `fire` runs on the hotkey thread.
#[cfg(windows)]
pub fn start(fire: fn()) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, VK_SPACE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("dsurf-launcher".into()).spawn(move || {
        // SAFETY: plain Win32 calls on this thread's own message queue.
        unsafe {
            if RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_SPACE)) == 0 {
                crate::log("dsurf: Ctrl+Shift+Space is taken by another app; the desktop launcher is off");
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    fire();
                }
            }
        }
    });
}

/// No global hotkey here (see the module docs).
#[cfg(not(windows))]
pub fn start(_fire: fn()) {}
