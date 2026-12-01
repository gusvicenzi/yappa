//! Native app menu. On macOS we keep Tauri's default menu (About, Edit with
//! copy/paste, Window, ...) and add "Settings…" (⌘,) to the app menu, where
//! Mac users expect it. Choosing it emits `menu://open-settings` to the UI.

use tauri::{AppHandle, Emitter, Runtime};

pub const OPEN_SETTINGS_ID: &str = "open-settings";
pub const OPEN_SETTINGS_EVENT: &str = "menu://open-settings";

/// Install the app menu. No-op on platforms without a global menu bar.
pub fn install<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};

        let menu = Menu::default(app)?;
        // The first submenu is the application menu ("Yappa"):
        // [About, separator, Services, ...]. Insert after About + separator.
        if let Some(app_menu) = menu.items()?.first().and_then(|i| i.as_submenu()) {
            let settings = MenuItem::with_id(
                app,
                OPEN_SETTINGS_ID,
                "Settings…",
                true,
                Some("CmdOrCtrl+,"),
            )?;
            let separator = PredefinedMenuItem::separator(app)?;
            app_menu.insert_items(&[&settings, &separator], 2)?;
        }
        app.set_menu(menu)?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    Ok(())
}

/// Route menu clicks to the frontend.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if id == OPEN_SETTINGS_ID
        && let Err(e) = app.emit(OPEN_SETTINGS_EVENT, ())
    {
        tracing::warn!(error = %e, "could not forward menu event");
    }
}
