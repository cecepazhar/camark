//! Gives the editor the chance to save before the main window closes.
//!
//! Every close request (title bar, Alt+F4, taskbar) is held back and passed to the frontend,
//! which answers through the `window_close` command. If the frontend does not react at all
//! (crashed or still loading) the window closes anyway after [`ANSWER_TIMEOUT`], so the app can
//! never become impossible to close.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{Emitter, WebviewWindow, WindowEvent};

/// Listened to in `frontend/src/lib/utils/leaveGuard.ts`.
const CLOSE_REQUESTED: &str = "camark://close-requested";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

static LAST_REQUEST: AtomicU64 = AtomicU64::new(0);
/// Number of the request the frontend has not reacted to yet; 0 = none.
static UNANSWERED: AtomicU64 = AtomicU64::new(0);

pub fn install(window: &WebviewWindow) {
    let handle = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };
        api.prevent_close();

        let request = LAST_REQUEST.fetch_add(1, Ordering::SeqCst) + 1;
        // Impatient clicks must not restart the timeout of the first one.
        let is_first = UNANSWERED
            .compare_exchange(0, request, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        if handle.emit(CLOSE_REQUESTED, ()).is_err() {
            let _ = handle.destroy();
            return;
        }
        if is_first {
            let window = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(ANSWER_TIMEOUT).await;
                if UNANSWERED.load(Ordering::SeqCst) == request {
                    let _ = window.destroy();
                }
            });
        }
    });
}

/// The frontend is alive and takes it from here.
pub fn acknowledge() {
    UNANSWERED.store(0, Ordering::SeqCst);
}
