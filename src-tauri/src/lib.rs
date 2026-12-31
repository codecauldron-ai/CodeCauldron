mod commands;
mod dto;
mod generation;
mod orb;
mod platform;
mod shortcuts;
mod skill_import;
mod speech;
mod state;
mod vault;

use cc_core::paths::{app_data_dir, DATABASE_FILENAME};
use cc_core::store::Database;
use tauri::menu::Menu;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{Manager, WindowEvent};
use tauri_plugin_global_shortcut::Builder as ShortcutPluginBuilder;

use crate::state::{load_settings, AppState};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(ShortcutPluginBuilder::new().build())
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .setup(|app| {
            let data_dir = app_data_dir()?;
            let database_path = data_dir.join(DATABASE_FILENAME);
            let mut database = Database::open(&database_path)?;
            let _ = database.recover_abandoned_scans()?;
            let settings = load_settings(&database).unwrap_or_default();
            let state = AppState::new(database, data_dir);
            app.manage(state.clone());

            if let Err(error) =
                shortcuts::replace_summon_shortcut(app.handle(), &state, &settings.shortcuts.summon)
                && let Ok(mut warnings) = state.startup_warnings.lock()
            {
                warnings.push(format!(
                    "全局快捷键 {} 注册失败（{}）。仍可使用窗口内快捷键或重新设置。",
                    settings.shortcuts.summon, error.message
                ));
            }

            if let Some(icon) = app.default_window_icon().cloned() {
                let show = tauri::menu::MenuItem::with_id(
                    app,
                    "tray-show",
                    "打开 CodeCauldron",
                    true,
                    None::<&str>,
                )?;
                let quit = tauri::menu::MenuItem::with_id(
                    app,
                    "tray-quit",
                    "退出 CodeCauldron",
                    true,
                    None::<&str>,
                )?;
                let orb_item = tauri::menu::MenuItem::with_id(
                    app,
                    "tray-orb",
                    "召唤码丹炉灵球",
                    true,
                    None::<&str>,
                )?;
                let menu = Menu::with_items(app, &[&show, &orb_item, &quit])?;
                TrayIconBuilder::with_id("main-tray")
                    .icon(icon)
                    .tooltip("码丹炉 CodeCauldron")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id().as_ref() {
                        "tray-show" => shortcuts::show_main_window(app),
                        "tray-orb" => {
                            let _ = orb::show(app);
                        }
                        "tray-quit" => app.exit(0),
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            shortcuts::show_main_window(tray.app_handle());
                        }
                    })
                    .build(app)?;
            }
            orb::show(app.handle())?;
            shortcuts::show_main_window(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::initialize_app,
            commands::register_project,
            commands::get_context,
            commands::refresh_project,
            commands::save_context,
            commands::remove_project,
            commands::set_project_pinned,
            commands::touch_project,
            commands::detect_foreground_project,
            commands::generate_prompt,
            commands::set_skill_enabled,
            commands::delete_skill,
            commands::reorder_skills,
            commands::save_generation_as_skill,
            commands::import_skill_folder,
            commands::import_skill_github,
            commands::save_provider,
            commands::delete_provider,
            commands::detect_ollama,
            commands::list_provider_models,
            speech::transcribe_audio,
            commands::test_provider,
            commands::search_history,
            commands::get_generation,
            commands::toggle_favorite,
            commands::delete_generation,
            commands::update_generation,
            commands::export_generation,
            commands::usage_summary,
            commands::get_setting,
            commands::set_setting,
            commands::copy_text,
            commands::inject_prompt,
            commands::preview_agent_command,
            commands::run_agent,
            commands::cancel_agent,
            commands::save_settings,
            commands::clear_all_data,
            commands::hide_main_window,
            commands::show_orb_window,
            commands::hide_orb_window,
            commands::set_orb_window_expanded,
            commands::get_orb_context,
            commands::send_orb_prompt,
            commands::list_market_skills,
            commands::search_market_skills,
            commands::open_external_url,
            commands::add_skill_triggers,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run CodeCauldron");
}

