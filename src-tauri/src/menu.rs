//! Native app menu (macOS): the items of Tauri's default menu (About, Edit
//! with copy/paste, Window, ...) plus "Settings…" (⌘,) in the app menu,
//! where Mac users expect it, labelled in the interface language (M15).
//! Choosing Settings emits `menu://open-settings` to the UI.

use tauri::{AppHandle, Emitter, Runtime};

use crate::locale::UiLanguage;

pub const OPEN_SETTINGS_ID: &str = "open-settings";
pub const OPEN_SETTINGS_EVENT: &str = "menu://open-settings";

/// Every label of the menu, in one language. Items that name the app take
/// it as `{app}`. The wording follows macOS's own menus in each language.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct Labels {
    about: &'static str,
    settings: &'static str,
    services: &'static str,
    hide: &'static str,
    hide_others: &'static str,
    quit: &'static str,
    file: &'static str,
    close_window: &'static str,
    edit: &'static str,
    undo: &'static str,
    redo: &'static str,
    cut: &'static str,
    copy: &'static str,
    paste: &'static str,
    select_all: &'static str,
    view: &'static str,
    fullscreen: &'static str,
    window: &'static str,
    minimize: &'static str,
    zoom: &'static str,
    help: &'static str,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn labels(lang: UiLanguage) -> Labels {
    match lang {
        UiLanguage::English => Labels {
            about: "About {app}",
            settings: "Settings…",
            services: "Services",
            hide: "Hide {app}",
            hide_others: "Hide Others",
            quit: "Quit {app}",
            file: "File",
            close_window: "Close Window",
            edit: "Edit",
            undo: "Undo",
            redo: "Redo",
            cut: "Cut",
            copy: "Copy",
            paste: "Paste",
            select_all: "Select All",
            view: "View",
            fullscreen: "Toggle Full Screen",
            window: "Window",
            minimize: "Minimize",
            zoom: "Zoom",
            help: "Help",
        },
        UiLanguage::PortugueseBr => Labels {
            about: "Sobre o {app}",
            settings: "Configurações…",
            services: "Serviços",
            hide: "Ocultar {app}",
            hide_others: "Ocultar Outros",
            quit: "Encerrar {app}",
            file: "Arquivo",
            close_window: "Fechar Janela",
            edit: "Editar",
            undo: "Desfazer",
            redo: "Refazer",
            cut: "Recortar",
            copy: "Copiar",
            paste: "Colar",
            select_all: "Selecionar Tudo",
            view: "Visualizar",
            fullscreen: "Alternar Tela Cheia",
            window: "Janela",
            minimize: "Minimizar",
            zoom: "Zoom",
            help: "Ajuda",
        },
    }
}

/// Build and set the app menu in `lang`; call again to relabel it. No-op on
/// platforms without a global menu bar.
pub fn install<R: Runtime>(app: &AppHandle<R>, lang: UiLanguage) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use tauri::menu::{
            AboutMetadata, HELP_SUBMENU_ID, Menu, MenuItem, PredefinedMenuItem, Submenu,
            WINDOW_SUBMENU_ID,
        };

        let l = labels(lang);
        let name = app.package_info().name.clone();
        let named = |label: &str| label.replace("{app}", &name);
        let about = AboutMetadata {
            name: Some(name.clone()),
            version: Some(app.package_info().version.to_string()),
            copyright: app.config().bundle.copyright.clone(),
            authors: app.config().bundle.publisher.clone().map(|p| vec![p]),
            ..Default::default()
        };
        let separator = || PredefinedMenuItem::separator(app);

        // Rust note: `&[&a, &b]` is a slice of `&dyn IsMenuItem`, so items of
        // different types (custom, predefined, submenu) fit in one list.
        let app_menu = Submenu::with_items(
            app,
            &name,
            true,
            &[
                &PredefinedMenuItem::about(app, Some(&named(l.about)), Some(about))?,
                &separator()?,
                &MenuItem::with_id(app, OPEN_SETTINGS_ID, l.settings, true, Some("CmdOrCtrl+,"))?,
                &separator()?,
                &PredefinedMenuItem::services(app, Some(l.services))?,
                &separator()?,
                &PredefinedMenuItem::hide(app, Some(&named(l.hide)))?,
                &PredefinedMenuItem::hide_others(app, Some(l.hide_others))?,
                &separator()?,
                &PredefinedMenuItem::quit(app, Some(&named(l.quit)))?,
            ],
        )?;
        let file = Submenu::with_items(
            app,
            l.file,
            true,
            &[&PredefinedMenuItem::close_window(
                app,
                Some(l.close_window),
            )?],
        )?;
        let edit = Submenu::with_items(
            app,
            l.edit,
            true,
            &[
                &PredefinedMenuItem::undo(app, Some(l.undo))?,
                &PredefinedMenuItem::redo(app, Some(l.redo))?,
                &separator()?,
                &PredefinedMenuItem::cut(app, Some(l.cut))?,
                &PredefinedMenuItem::copy(app, Some(l.copy))?,
                &PredefinedMenuItem::paste(app, Some(l.paste))?,
                &PredefinedMenuItem::select_all(app, Some(l.select_all))?,
            ],
        )?;
        let view = Submenu::with_items(
            app,
            l.view,
            true,
            &[&PredefinedMenuItem::fullscreen(app, Some(l.fullscreen))?],
        )?;
        // The fixed ids tell macOS which menus list the open windows and
        // hold the Help search field.
        let window = Submenu::with_id_and_items(
            app,
            WINDOW_SUBMENU_ID,
            l.window,
            true,
            &[
                &PredefinedMenuItem::minimize(app, Some(l.minimize))?,
                &PredefinedMenuItem::maximize(app, Some(l.zoom))?,
                &separator()?,
                &PredefinedMenuItem::close_window(app, Some(l.close_window))?,
            ],
        )?;
        let help = Submenu::with_id_and_items(app, HELP_SUBMENU_ID, l.help, true, &[])?;

        let menu = Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window, &help])?;
        app.set_menu(menu)?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, lang);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_labels_every_item() {
        for lang in [UiLanguage::English, UiLanguage::PortugueseBr] {
            let l = labels(lang);
            for label in [
                l.about,
                l.settings,
                l.services,
                l.hide,
                l.hide_others,
                l.quit,
                l.file,
                l.close_window,
                l.edit,
                l.undo,
                l.redo,
                l.cut,
                l.copy,
                l.paste,
                l.select_all,
                l.view,
                l.fullscreen,
                l.window,
                l.minimize,
                l.zoom,
                l.help,
            ] {
                assert!(!label.is_empty(), "{lang:?}");
            }
            assert!(l.about.contains("{app}") && l.quit.contains("{app}"));
        }
    }
}
