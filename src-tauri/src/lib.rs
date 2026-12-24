mod badge;
mod media;

use std::sync::Mutex;
use std::time::Instant;

use base64::Engine;
use serde::Deserialize;
use tauri::{
    menu::{CheckMenuItem, ContextMenu, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::PageLoadEvent,
    AppHandle, LogicalPosition, Manager, Position, State, Url, WebviewUrl, WebviewWindowBuilder,
    Window, WindowEvent,
    };
    use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};
use tauri_plugin_updater::UpdaterExt;
use tauri_plugin_opener::open_url;

const INIT_SCRIPT: &str = include_str!("../../src/main-init.js");

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContextMenuParams {
    x: f64,
    y: f64,
    selection_text: String,
    is_editable: bool,
    has_image_contents: bool,
    src_url: Option<String>,
    image_data: Option<String>,
}

#[derive(Default)]
struct MenuState {
    latest: Mutex<Option<ContextMenuParams>>,
}

#[derive(Default)]
struct MediaState {
    last_guidance: Mutex<Option<(String, Instant)>>,
}

struct TrayState {
    tray: Mutex<Option<tauri::tray::TrayIcon>>,
    start_with_windows: Mutex<CheckMenuItem<tauri::Wry>>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaErrorPayload {
    name: String,
    #[serde(default)]
    media_types: Vec<String>,
}

fn window_icon() -> tauri::image::Image<'static> {
    tauri::image::Image::from_bytes(include_bytes!("../../assets/icon.png"))
        .expect("valid application icon")
}

fn update_badge(app: &AppHandle, count: u32) {
    if let Some(state) = app.try_state::<TrayState>() {
        if let Ok(tray) = state.tray.lock() {
            if let Some(tray) = tray.as_ref() {
                let _ = tray.set_icon(Some(badge::tray_image(count)));
            }
        }
    }

    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_icon(if count == 0 {
            window_icon()
        } else {
            badge::window_dot_image()
        });
        #[cfg(target_os = "windows")]
        {
            let _ = main.set_overlay_icon(if count == 0 {
                None
            } else {
                Some(badge::overlay_image(count))
            });
        }
        #[cfg(not(target_os = "windows"))]
        {
            // Pass the real count so the native badge shows the exact number.
            let _ = main.set_badge_count(if count == 0 { None } else { Some(count as i64) });
        }
    }
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn show_about(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("about") {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }

    let builder = match WebviewWindowBuilder::new(app, "about", WebviewUrl::App("about.html".into()))
        .title("About Messenger")
        .inner_size(400.0, 450.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .icon(window_icon())
    {
        Ok(builder) => builder,
        Err(err) => {
            log::error!("Failed to set About icon: {err}");
            return;
        }
    };

    match builder.build() {
        Ok(window) => {
            let _ = window.show();
            let _ = window.set_focus();
        }
        Err(err) => log::error!("Failed to create About window: {err}"),
    }
}

fn is_allowed_navigation(url: &Url) -> bool {
    if url.scheme() == "about" {
        return true;
    }

    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let is_messenger = host == "messenger.com" || host.ends_with(".messenger.com");
    let is_facebook = host == "facebook.com" || host.ends_with(".facebook.com");

    if is_messenger {
        return true;
    }

    if !is_facebook {
        return false;
    }

    let path = url.path();
    path == "/"
        || path.starts_with("/messages")
        || path.starts_with("/login")
        || path.starts_with("/checkpoint")
}

fn open_external_url(url: &str) -> Result<(), String> {
    open_url(url.to_string(), None::<&str>).map_err(|err| err.to_string())
}

fn media_label(media_types: &[String]) -> String {
    let audio = media_types.iter().any(|t| t == "audio");
    let video = media_types.iter().any(|t| t == "video");

    if audio && video {
        "microphone and camera".to_string()
    } else if video {
        "camera".to_string()
    } else if audio {
        "microphone".to_string()
    } else {
        "microphone or camera".to_string()
    }
}

fn media_settings_url(media_type: Option<&str>) -> Option<String> {
    let media_type = media_type.unwrap_or("audio");

    #[cfg(target_os = "macos")]
    {
        Some(if media_type == "video" {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera".to_string()
        } else {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone".to_string()
        })
    }

    #[cfg(target_os = "windows")]
    {
        Some(if media_type == "video" {
            "ms-settings:privacy-webcam".to_string()
        } else {
            "ms-settings:privacy-microphone".to_string()
        })
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = media_type;
        None
    }
}

fn media_type_list(types: &[String]) -> Vec<String> {
    types
        .iter()
        .filter(|t| *t == "audio" || *t == "video")
        .cloned()
        .collect()
}

fn should_show_guidance(
    state: &MediaState,
    key: &str,
    media_types: &[String],
) -> Result<bool, String> {
    let mut guard = state
        .last_guidance
        .lock()
        .map_err(|_| "Media guidance state lock poisoned")?;
    let now = Instant::now();

    let show = match guard.as_ref() {
        Some((previous_key, previous_at)) => {
            let overlaps = media_types
                .iter()
                .any(|media_type| previous_key.split(',').any(|t| t == media_type));
            !(previous_key == key || overlaps)
                || now.duration_since(*previous_at) >= std::time::Duration::from_millis(1500)
        }
        None => true,
    };

    if show {
        *guard = Some((key.to_string(), now));
    }

    Ok(show)
}

fn media_settings_url_for(payload: &MediaErrorPayload) -> Option<String> {
    media_settings_url(payload.media_types.first().map(String::as_str))
}

#[tauri::command]
async fn report_media_error(
    app: AppHandle,
    state: State<'_, MediaState>,
    payload: MediaErrorPayload,
) -> Result<(), String> {
    let media_types = media_type_list(&payload.media_types);
    let key = payload.name.clone();

    if !should_show_guidance(&state, &key, &media_types)? {
        return Ok(());
    }

    let label = media_label(&media_types);
    let detail = match payload.name.as_str() {
        "NotAllowedError" => format!(
            "Permission to use the {label} was denied. Open system privacy settings and allow Messenger desktop access. After correcting the problem, retry the call in Messenger."
        ),
        "NotFoundError" => format!(
            "No {label} was found. Connect or enable the device, then retry the call."
        ),
        "NotReadableError" => format!(
            "The {label} is unavailable or is being used by another application. Close the other application and retry the call."
        ),
        "SecurityError" => format!(
            "The call could not access the {label} because the browser context is not secure."
        ),
        _ => return Ok(()),
    };

    let buttons = if payload.name == "NotAllowedError" {
        MessageDialogButtons::YesNoCancelCustom(
            "Open Settings".to_string(),
            "Not now".to_string(),
            "Cancel".to_string(),
        )
    } else {
        MessageDialogButtons::Ok
    };

    let result = app
        .dialog()
        .message(detail)
        .title("Call could not start")
        .kind(MessageDialogKind::Error)
        .buttons(buttons)
        .blocking_show_with_result();

    let accepted = matches!(result, MessageDialogResult::Yes)
        || matches!(result, MessageDialogResult::Custom(ref value) if value == "Open Settings");

    if accepted {
        if let Some(url) = media_settings_url_for(&payload) {
            if let Err(err) = open_external_url(&url) {
                log::error!("Failed to open media settings: {err}");
            }
        }
    }

    Ok(())
}

async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = reqwest::Client::new()
        .get(url)
        .send()
        .await
        .map_err(|err| format!("Failed to fetch image: {err}"))?;

    if !response.status().is_success() {
        return Err(format!("Failed to fetch image: HTTP {}", response.status()));
    }

    response
        .bytes()
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|err| format!("Failed to read image: {err}"))
}

async fn save_image_impl(app: AppHandle, state: &MenuState) -> Result<String, String> {
    let params = {
        let guard = state
            .latest
            .lock()
            .map_err(|_| "Menu state lock poisoned")?;
        guard
            .clone()
            .ok_or_else(|| "No image is available to save".to_string())?
    };

    let bytes = if let Some(data) = params.image_data.as_deref() {
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|err| format!("Invalid image data: {err}"))?
    } else if let Some(url) = params.src_url.as_deref() {
        fetch_bytes(url).await?
    } else {
        return Err("No image is available to save".to_string());
    };

    let selected = app
        .dialog()
        .file()
        .set_file_name("image.png")
        .blocking_save_file()
        .ok_or_else(|| "Save cancelled".to_string())?;

    let path = selected.into_path().map_err(|err| err.to_string())?;

    std::fs::write(&path, bytes).map_err(|err| format!("Failed to save image: {err}"))?;

    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
async fn save_image(app: AppHandle, state: State<'_, MenuState>) -> Result<String, String> {
    save_image_impl(app, &state).await
}

#[tauri::command]
fn show_context_menu(
    window: Window,
    state: State<'_, MenuState>,
    params: ContextMenuParams,
) -> Result<(), String> {
    *state
        .latest
        .lock()
        .map_err(|_| "Menu state lock poisoned")? = Some(params.clone());

    let copy = if !params.selection_text.is_empty() {
        Some(
            PredefinedMenuItem::copy(&window, None).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let cut = if params.is_editable {
        Some(
            PredefinedMenuItem::cut(&window, None).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let paste = if params.is_editable {
        Some(
            PredefinedMenuItem::paste(&window, None).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let select_all = if params.is_editable {
        Some(
            PredefinedMenuItem::select_all(&window, None).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let edit_separator = if params.is_editable {
        Some(
            PredefinedMenuItem::separator(&window).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let save = if params.has_image_contents {
        Some(
            MenuItem::with_id(&window, "ctx-save-image", "Save Image", true, None::<&str>)
                .map_err(|err| err.to_string())?,
        )
    } else {
        None
    };
    let save_separator = if params.has_image_contents {
        Some(
            PredefinedMenuItem::separator(&window).map_err(|err| err.to_string())?,
        )
    } else {
        None
    };

    let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = Vec::new();
    if let Some(item) = copy.as_ref() {
        items.push(item);
    }
    if let Some(item) = cut.as_ref() {
        items.push(item);
    }
    if let Some(item) = paste.as_ref() {
        items.push(item);
    }
    if let Some(item) = select_all.as_ref() {
        items.push(item);
    }
    if let Some(item) = edit_separator.as_ref() {
        items.push(item);
    }
    if let Some(item) = save.as_ref() {
        items.push(item);
    }
    if let Some(item) = save_separator.as_ref() {
        items.push(item);
    }

    if items.is_empty() {
        return Ok(());
    }

    let menu = Menu::with_items(&window, &items).map_err(|err| err.to_string())?;
    menu.popup_at(
        window.clone(),
        Position::Logical(LogicalPosition::new(params.x, params.y)),
    )
    .map_err(|err| err.to_string())?;

    Ok(())
}

async fn check_for_updates_impl(app: AppHandle, interactive: bool) -> Result<Option<String>, String> {
    let updater = app.updater().map_err(|err| err.to_string())?;

    match updater.check().await {
        Ok(Some(update)) => {
            let version = update.version.to_string();

            if !interactive {
                log::info!("Update available: {version}");
                return Ok(Some(version));
            }

            let downloaded = update
                .download(|_chunk, _total| {}, || {})
                .await
                .map_err(|err| err.to_string())?;

            let choice = app
                .dialog()
                .message(format!(
                    "A new version of Messenger ({version}) is ready to install."
                ))
                .title("Messenger Update")
                .buttons(MessageDialogButtons::YesNoCancelCustom(
                    "Restart now".to_string(),
                    "Not now".to_string(),
                    "Cancel".to_string(),
                ))
                .blocking_show_with_result();

            if matches!(choice, MessageDialogResult::Yes) {
                update
                    .install(downloaded)
                    .map_err(|err| err.to_string())?;
                app.restart();
            }

            Ok(Some(version))
        }
        Ok(None) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[tauri::command]
fn set_unread_count(app: AppHandle, count: u32) {
    update_badge(&app, count);
}

#[tauri::command]
async fn check_for_updates(app: AppHandle) -> Result<Option<String>, String> {
    check_for_updates_impl(app, true).await
}

#[tauri::command]
fn get_version(app: AppHandle) -> Result<String, String> {
    Ok(app.package_info().version.to_string())
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    open_external_url(&url)
}

#[tauri::command]
fn close_window(app: AppHandle, label: String) -> Result<(), String> {
    match app.get_webview_window(&label) {
        Some(window) => window.close().map_err(|err| err.to_string()),
        None => Ok(()),
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_version,
            open_external,
            close_window,
            report_media_error,
            show_context_menu,
            save_image,
                        check_for_updates,
                        set_unread_count
                    ])
        .on_window_event(move |window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            let _ = app.manage(MediaState::default());
            let _ = app.manage(MenuState::default());

            // Splash screen, dismissed as soon as Messenger has finished loading.
            let _splash = WebviewWindowBuilder::new(
                app.handle(),
                "splash",
                WebviewUrl::App("splash.html".into()),
            )
            .title("Messenger")
            .inner_size(400.0, 500.0)
            .decorations(false)
            .transparent(true)
            .resizable(false)
            .skip_taskbar(true)
            .icon(window_icon())?
            .build()?;

            let _main_window = WebviewWindowBuilder::new(
                app.handle(),
                "main",
                WebviewUrl::External("https://www.messenger.com".parse().expect("valid url")),
            )
            .title("Messenger")
            .inner_size(1000.0, 800.0)
            .visible(false)
            .icon(window_icon())?
            .initialization_script(INIT_SCRIPT.to_string())
            .on_navigation(move |url| {
                if url.scheme() == "about" {
                    return true;
                }

                let host = url.host_str().unwrap_or("").to_ascii_lowercase();
                if host == "l.facebook.com" || host == "lm.facebook.com" {
                    if let Some(target) = url
                        .query_pairs()
                        .find(|(key, _)| key == "u")
                        .map(|(_, value)| value.to_string())
                    {
                        if let Err(err) = open_external_url(&target) {
                            log::error!("Failed to open redirected URL: {err}");
                        }
                        return false;
                    }
                }

                if is_allowed_navigation(url) {
                    true
                } else {
                    if let Err(err) = open_external_url(url.as_str()) {
                        log::error!("Failed to open external URL: {err}");
                    }
                    false
                }
            })
            .on_new_window(move |url, _features| {
                if url.as_str() == "about:blank" {
                    return tauri::webview::NewWindowResponse::Allow;
                }

                if let Err(err) = open_external_url(url.as_str()) {
                    log::error!("Failed to open external URL: {err}");
                }
                tauri::webview::NewWindowResponse::Deny
            })
            .on_permission_request(|webview, kind| {
                let url = webview
                    .url()
                    .unwrap_or_else(|_| Url::parse("about:blank").expect("valid url"));
                media::permission_response(kind, &url)
            })
            .on_document_title_changed(move |_window, _title| {
                // The unread count is pushed by the initialization script.
            })
            .on_page_load({
                let app_handle = app.handle().clone();
                move |_webview, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        if let Some(splash) = app_handle.get_webview_window("splash") {
                            let _ = splash.close();
                        }

                        if let Some(main) = app_handle.get_webview_window("main") {
                            let _ = main.show();
                            let _ = main.set_focus();
                        }

                        let app_handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = check_for_updates_impl(app_handle, false).await {
                                log::warn!("Update check failed: {err}");
                            }
                        });
                    }
                }
            })
            .build()?;

        let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
        let app_menu = build_app_menu(app.handle())?;
        let (tray_menu, start_item) = build_tray_menu(app.handle(), autostart_enabled)?;

        let tray = TrayIconBuilder::with_id("main-tray")
            .icon(badge::tray_image(0))
            .menu(&tray_menu)
            .tooltip("Messenger")
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main(tray.app_handle());
                }
            })
            .build(app.handle())?;

        app.manage(TrayState {
            tray: Mutex::new(Some(tray)),
            start_with_windows: Mutex::new(start_item),
        });

        let _ = app_menu.set_as_app_menu();

        app.on_menu_event(move |app, event| match event.id().as_ref() {
            "show-app" | "tray-show-app" | "menu-show-app" => show_main(app),
            "about" | "tray-about" | "menu-about" => show_about(app),
            "quit" | "tray-quit" | "menu-quit" => app.exit(0),
            "menu-check-updates" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    match check_for_updates_impl(app_handle.clone(), true).await {
                        Ok(Some(_)) => {}
                        Ok(None) => {
                            let _ = app_handle
                                .dialog()
                                .message("You are up to date.")
                                .title("Messenger Update")
                                .blocking_show();
                        }
                        Err(err) => {
                            let _ = app_handle
                                .dialog()
                                .message(err)
                                .title("Update Error")
                                .blocking_show();
                        }
                    }
                });
            }
            "start-with-windows" => {
                let enabled = {
                    let manager = app.autolaunch();
                    let current = manager.is_enabled().unwrap_or(false);
                    if current {
                        manager.disable().ok();
                    } else {
                        manager.enable().ok();
                    }
                    !current
                };

                if let Some(state) = app.try_state::<TrayState>() {
                    if let Ok(item) = state.start_with_windows.lock() {
                        let _ = item.set_checked(enabled);
                    }
                }
            }
            "menu-reload" | "menu-force-reload" => {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.reload();
                }
            }
            "menu-reset-zoom" => {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.set_zoom(1.0);
                }
            }
            "menu-zoom-in" => {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.set_zoom(1.2);
                }
            }
            "menu-zoom-out" => {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.set_zoom(0.9);
                }
            }
            "menu-fullscreen" => {
                if let Some(main) = app.get_webview_window("main") {
                    if let Ok(fullscreen) = main.is_fullscreen() {
                        let _ = main.set_fullscreen(!fullscreen);
                    }
                }
            }
            "ctx-save-image" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<MenuState>();
                    if let Err(err) = save_image_impl(app_handle.clone(), &state).await {
                        log::error!("Failed to save image: {err}");
                        let _ = app_handle
                            .dialog()
                            .message(err)
                            .title("Save Image")
                            .blocking_show();
                    }
                });
            }
            _ => {}
        });

        Ok(())
    })
    .run(tauri::generate_context!()).expect("failed to run Messenger")
}

fn build_app_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let show_app = MenuItem::with_id(app, "menu-show-app", "Show App", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "menu-quit", "Quit", true, None::<&str>)?;
    let about = MenuItem::with_id(app, "menu-about", "About", true, None::<&str>)?;
    let check_updates =
        MenuItem::with_id(app, "menu-check-updates", "Check for Updates", true, None::<&str>)?;

    let file_submenu = Submenu::with_items(
        app,
        "File",
        true,
        &[&show_app, &PredefinedMenuItem::separator(app)?, &quit],
    )?;

    let edit_submenu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let reload = MenuItem::with_id(app, "menu-reload", "Reload", true, None::<&str>)?;
    let force_reload = MenuItem::with_id(app, "menu-force-reload", "Force Reload", true, None::<&str>)?;
    let reset_zoom = MenuItem::with_id(app, "menu-reset-zoom", "Reset Zoom", true, None::<&str>)?;
    let zoom_in = MenuItem::with_id(app, "menu-zoom-in", "Zoom In", true, None::<&str>)?;
    let zoom_out = MenuItem::with_id(app, "menu-zoom-out", "Zoom Out", true, None::<&str>)?;
    let fullscreen = MenuItem::with_id(app, "menu-fullscreen", "Toggle Full Screen", true, None::<&str>)?;
    let view_sep1 = PredefinedMenuItem::separator(app)?;
    let view_sep2 = PredefinedMenuItem::separator(app)?;

    let view_submenu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &reload,
            &force_reload,
            &view_sep1,
            &reset_zoom,
            &zoom_in,
            &zoom_out,
            &view_sep2,
            &fullscreen,
        ],
    )?;

    let help_submenu = Submenu::with_items(
        app,
        "Help",
        true,
        &[&about, &check_updates],
    )?;

    Menu::with_items(app, &[&file_submenu, &edit_submenu, &view_submenu, &help_submenu])
}

fn build_tray_menu(
    app: &tauri::AppHandle,
    checked: bool,
) -> tauri::Result<(Menu<tauri::Wry>, CheckMenuItem<tauri::Wry>)> {
    let start_with_windows =
        CheckMenuItem::with_id(app, "start-with-windows", "Start with Windows", true, checked, None::<&str>)?;
    let show_app = MenuItem::with_id(app, "tray-show-app", "Show App", true, None::<&str>)?;
    let about = MenuItem::with_id(app, "tray-about", "About", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray-quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &start_with_windows,
            &show_app,
            &about,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    Ok((menu, start_with_windows))
}