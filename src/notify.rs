//! A desktop notification when a run ends while the app is in the background (Preferences, Interface: "Tell me
//! when a run ends"). Natively through the system's notifications (notify-rust); in the browser through the page's
//! Notification API, which asks for permission once, on a click of Run.

/// Whether the app is in the background: its window not focused (natively), its page hidden or not focused (in the
/// browser).
pub fn in_background(ctx: &egui::Context) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return false;
        };
        doc.hidden() || !doc.has_focus().unwrap_or(true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.input(|i| i.viewport().focused) == Some(false)
    }
}

/// Asks for permission to notify, if it was never asked (the browser; a no-op natively). Call it from a click.
pub fn ask() {
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::{Notification, NotificationPermission};
        if Notification::permission() == NotificationPermission::Default {
            let _ = Notification::request_permission();
        }
    }
}

/// Shows a notification: `title` and a line under it. On Windows a click on it brings the window to the front.
pub fn send(ctx: &egui::Context, title: &str, body: &str) {
    #[cfg(not(windows))]
    let _ = ctx;
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::{Notification, NotificationOptions, NotificationPermission};
        if Notification::permission() == NotificationPermission::Granted {
            let o = NotificationOptions::new();
            o.set_body(body);
            o.set_tag("pixelago-run");
            let _ = Notification::new_with_options(title, &o);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (title, body) = (title.to_string(), body.to_string());
        #[cfg(windows)]
        let ctx = ctx.clone();
        // (off the frame: the system's notification service may take a moment to answer)
        std::thread::spawn(move || {
            let mut n = notify_rust::Notification::new();
            n.appname("Pixelago").summary(&title).body(&body);
            #[cfg(windows)]
            if windows::name_app() {
                n.app_id(windows::APP_ID);
            }
            let shown = n.show();
            // (this thread waits until it is clicked or gone)
            #[cfg(windows)]
            if let Ok(shown) = shown {
                let _ = shown.wait_for_response(|r: &notify_rust::NotificationResponse| {
                    if matches!(r, notify_rust::NotificationResponse::Default) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx.request_repaint();
                    }
                });
            }
            #[cfg(not(windows))]
            let _ = shown;
        });
    }
}

/// What Windows shows a notification under: a program that is not installed has to say what it is called and where its
/// icon is, else its notifications are shown as Windows PowerShell's.
#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    pub const APP_ID: &str = "Pixelago";

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(
            root: *mut c_void,
            key: *const u16,
            name: *const u16,
            kind: u32,
            data: *const c_void,
            size: u32,
        ) -> i32;
    }
    /// (the handle is its number with the sign kept: winreg.h)
    const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001_u32 as i32 as isize as *mut c_void;
    const REG_SZ: u32 = 1;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    fn set(name: &str, value: &std::ffi::OsStr) -> bool {
        let key = wide(format!("Software\\Classes\\AppUserModelId\\{APP_ID}").as_ref());
        let (name, value) = (wide(name.as_ref()), wide(value));
        let size = (value.len() * 2) as u32;
        // SAFETY: the texts end in a 0 and live through the call, and `size` is the value's, its 0 with it
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                size,
            ) == 0
        }
    }

    /// Tells Windows the app's name and icon, for this user (the icon as a file: it reads none from a program). False
    /// where it cannot be told.
    pub fn name_app() -> bool {
        let dir = crate::bundle::data_dir();
        let icon = dir.join("pixelago.png");
        if std::fs::read(&icon).is_ok_and(|old| old == crate::ICON)
            || std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&icon, crate::ICON))
                .is_ok()
        {
            set("IconUri", icon.as_os_str());
        }
        set("DisplayName", "Pixelago".as_ref())
    }
}
