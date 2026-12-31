use cc_core::{CcError, CcResult};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder,
};

pub const ORB_LABEL: &str = "orb";
const COLLAPSED_WIDTH: f64 = 132.0;
const COLLAPSED_HEIGHT: f64 = 132.0;
const EXPANDED_WIDTH: f64 = 428.0;
const EXPANDED_HEIGHT: f64 = 304.0;
const SCREEN_RIGHT_MARGIN: f64 = 22.0;
const SCREEN_BOTTOM_MARGIN: f64 = 128.0;

fn window_error(action: &str, error: impl std::fmt::Display) -> CcError {
    CcError::new(
        "ORB_WINDOW_FAILED",
        format!("无法{action}码丹炉灵球: {error}"),
    )
}

fn initial_position(app: &AppHandle, width: f64, height: f64) -> (f64, f64) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let position = monitor.position();
        let size = monitor.size();
        let logical_x = position.x as f64 / scale;
        let logical_y = position.y as f64 / scale;
        let logical_width = size.width as f64 / scale;
        let logical_height = size.height as f64 / scale;
        return (
            logical_x + logical_width - width - SCREEN_RIGHT_MARGIN,
            logical_y + logical_height - height - SCREEN_BOTTOM_MARGIN,
        );
    }
    (SCREEN_RIGHT_MARGIN, SCREEN_BOTTOM_MARGIN)
}

fn ensure_window(app: &AppHandle) -> CcResult<tauri::WebviewWindow> {
    if let Some(window) = app.get_webview_window(ORB_LABEL) {
        return Ok(window);
    }

    let (x, y) = initial_position(app, COLLAPSED_WIDTH, COLLAPSED_HEIGHT);
    let builder = WebviewWindowBuilder::new(
        app,
        ORB_LABEL,
        WebviewUrl::App("index.html?orb=1".into()),
    )
    .title("码丹炉灵球")
    .inner_size(COLLAPSED_WIDTH, COLLAPSED_HEIGHT)
    .position(x, y)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .skip_taskbar(true)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .visible(false)
    .focused(false);

    #[cfg(target_os = "windows")]
    let builder = builder.no_redirection_bitmap(true);

    builder.build().map_err(|error| {
        window_error("创建", error)
    })
}

pub fn show(app: &AppHandle) -> CcResult<()> {
    set_expanded(app, false)?;
    let window = app
        .get_webview_window(ORB_LABEL)
        .ok_or_else(|| CcError::new("ORB_WINDOW_MISSING", "码丹炉灵球窗口尚未创建"))?;
    let _ = window.emit("orb://reset", ());
    window.show().map_err(|error| window_error("显示", error))?;
    window
        .set_focus()
        .map_err(|error| window_error("聚焦", error))
}

pub fn hide(app: &AppHandle) -> CcResult<()> {
    let _ = set_expanded(app, false);
    if let Some(window) = app.get_webview_window(ORB_LABEL) {
        window.hide().map_err(|error| window_error("隐藏", error))?;
    }
    Ok(())
}

pub fn set_expanded(app: &AppHandle, expanded: bool) -> CcResult<()> {
    let window = ensure_window(app)?;
    let (new_width, new_height) = if expanded {
        (EXPANDED_WIDTH, EXPANDED_HEIGHT)
    } else {
        (COLLAPSED_WIDTH, COLLAPSED_HEIGHT)
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
        let old_width = size.width as f64 / scale;
        let old_height = size.height as f64 / scale;
        let new_x = position.x as f64 / scale - (new_width - old_width);
        let new_y = position.y as f64 / scale - (new_height - old_height);
        window
            .set_position(LogicalPosition::new(new_x, new_y))
            .map_err(|error| window_error("调整位置", error))?;
    }
    window
        .set_size(LogicalSize::new(new_width, new_height))
        .map_err(|error| window_error("调整尺寸", error))
}
