use std::str::FromStr;

use cc_core::{CcError, CcResult};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::{AppState, lock_error};

pub fn replace_summon_shortcut(
    app: &AppHandle,
    state: &AppState,
    new_shortcut: &str,
) -> CcResult<()> {
    Shortcut::from_str(new_shortcut).map_err(|_| {
        CcError::validation(format!("无法识别全局快捷键：{new_shortcut}"))
    })?;
    let mut current = state
        .registered_shortcut
        .lock()
        .map_err(|_| lock_error())?;
    if current.as_deref() == Some(new_shortcut) {
        return Ok(());
    }

    let previous = current.clone();
    if let Some(previous) = previous.as_deref() {
        let _ = app.global_shortcut().unregister(previous);
        *current = None;
    }
    if let Err(error) = register_handler(app, new_shortcut) {
        if let Some(previous) = previous.as_deref() {
            let _ = register_handler(app, previous);
            *current = Some(previous.to_string());
        }
        return Err(CcError::new(
            "SHORTCUT_REGISTER_FAILED",
            format!("全局快捷键注册失败（{new_shortcut}）：{error}"),
        ));
    }
    *current = Some(new_shortcut.to_string());
    Ok(())
}

fn register_handler(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let handle = app.clone();
    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                summon(&handle);
                let _ = app;
            }
        })
        .map_err(|error| error.to_string())
}

pub fn summon(app: &AppHandle) {
    let state = app.state::<AppState>().inner().clone();
    let captured = crate::platform::capture_foreground_window();
    let mut target_title = None;
    if let Some(identity) = captured
        && identity.pid != std::process::id()
    {
        target_title = Some(identity.display_name());
        if let Ok(mut target) = state.target.lock() {
            *target = Some(identity);
        }
    } else if let Ok(target) = state.target.lock() {
        target_title = target.as_ref().map(|identity| identity.display_name());
    }
    let _ = app.emit("target://changed", target_title);

    show_main_window(app);
    let _ = app.emit("shortcut://triggered", ());
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
