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

/// Shows a notification: `title` and a line under it.
pub fn send(title: &str, body: &str) {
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
        // (off the frame: the system's notification service may take a moment to answer)
        std::thread::spawn(move || {
            let _ = notify_rust::Notification::new()
                .appname("Pixelago")
                .summary(&title)
                .body(&body)
                .show();
        });
    }
}
