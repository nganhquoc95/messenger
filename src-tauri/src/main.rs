#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

mod security;

use security::{LockStatus, SecurityManager};
use std::{thread, time::Duration};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_opener::OpenerExt;

const MESSENGER_URL: &str = "https://www.messenger.com";

fn is_domain(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn is_allowed_messenger_url(url: &Url) -> bool {
    if url.scheme() == "about" {
        return true;
    }
    if url.scheme() != "https" {
        return false;
    }

    let Some(host) = url.host_str() else {
        return false;
    };

    if is_domain(host, "messenger.com") {
        return true;
    }

    is_domain(host, "facebook.com")
        && matches!(url.path(), "/" | "/messages" | "/login" | "/checkpoint")
        || (is_domain(host, "facebook.com")
            && ["/messages", "/login", "/checkpoint"]
                .iter()
                .any(|prefix| url.path().starts_with(&format!("{prefix}/"))))
}

fn is_local_app_origin(url: &Url) -> bool {
    (url.scheme() == "tauri" && url.host_str() == Some("localhost"))
        || (url.scheme() == "http" && url.host_str() == Some("tauri.localhost"))
}

fn is_local_app_page(url: &Url, page: &str) -> bool {
    is_local_app_origin(url) && url.path() == format!("/{page}")
}

fn should_allow_main_navigation(url: &Url, is_locked: bool) -> bool {
    if is_allowed_messenger_url(url) {
        !is_locked
    } else if is_local_app_page(url, "lock.html") {
        is_locked
    } else {
        false
    }
}

fn local_app_url(page: &str) -> Result<Url, String> {
    let url = if cfg!(target_os = "windows") {
        format!("http://tauri.localhost/{page}")
    } else {
        format!("tauri://localhost/{page}")
    };
    Url::parse(&url).map_err(|error| error.to_string())
}

fn main_initialization_script() -> String {
    let mut script = String::new();
    script.push_str("if (location.pathname.endsWith('/lock.html')) {\n");
    script.push_str(include_str!("../generated/lock-screen.js"));
    script.push_str("\n} else if (location.hostname.toLowerCase().endsWith('messenger.com') || location.hostname.toLowerCase().endsWith('facebook.com')) {\n");
    script.push_str(include_str!("../generated/messenger-init.js"));
    script.push_str(include_str!("../generated/message-attention.js"));
    script.push_str(include_str!("../generated/lock-activity.js"));
    script.push_str("\n}");
    script
}

fn message_monitor_initialization_script() -> String {
    include_str!("../generated/lock-message-monitor.js").to_string()
}

fn open_external(app: &AppHandle, url: &Url) {
    let target = if matches!(url.host_str(), Some("l.facebook.com" | "lm.facebook.com")) {
        url.query_pairs()
            .find_map(|(key, value)| (key == "u").then(|| value.into_owned()))
            .and_then(|value| Url::parse(&value).ok())
            .unwrap_or_else(|| url.clone())
    } else {
        url.clone()
    };

    if matches!(target.scheme(), "https" | "http" | "mailto") {
        if let Err(error) = app.opener().open_url(target.as_str(), None::<&str>) {
            eprintln!("Failed to open external URL: {error}");
        }
    }
}

fn lock_application(app: &AppHandle) -> Result<(), String> {
    let security = app.state::<SecurityManager>();
    let (changed, persistence_error) = match security.lock() {
        Ok(changed) => (changed, None),
        Err(error) if security.is_locked() => {
            eprintln!("Could not persist application lock state: {error}");
            (true, Some(error))
        }
        Err(error) => return Err(error),
    };
    if !changed {
        return Ok(());
    }

    if let Some(window) = app.get_webview_window("security") {
        if let Err(error) = window.close() {
            eprintln!("Could not close security settings during lock: {error}");
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        window
            .navigate(local_app_url("lock.html")?)
            .map_err(|error| format!("Could not show the application lock screen: {error}"))?;
    } else {
        return Err("Messenger window is unavailable".to_string());
    }
    if let Some(error) = persistence_error {
        return Err(error);
    }
    Ok(())
}

fn open_security_window(app: &AppHandle) -> tauri::Result<()> {
    if app.state::<SecurityManager>().is_locked() {
        show_main_window(app);
        return Ok(());
    }
    if let Some(window) = app.get_webview_window("security") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }

    let window =
        WebviewWindowBuilder::new(app, "security", WebviewUrl::App("security.html".into()))
            .title("Messenger Security")
            .inner_size(540.0, 680.0)
            .min_inner_size(360.0, 520.0)
            .resizable(true)
            .initialization_script(include_str!("../generated/security-settings.js"))
            .on_navigation(|url| is_local_app_page(url, "security.html"))
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
            .build()?;
    window.set_focus()?;
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.unminimize() {
            eprintln!("Failed to restore Messenger window: {error}");
        }
        if let Err(error) = window.show() {
            eprintln!("Failed to show Messenger window: {error}");
        }
        if let Err(error) = window.set_focus() {
            eprintln!("Failed to focus Messenger window: {error}");
        }
    }
}

fn unread_count(title: &str) -> u32 {
    title
        .trim()
        .strip_prefix('(')
        .and_then(|title| title.split_once(')'))
        .and_then(|(count, _)| count.parse().ok())
        .unwrap_or(0)
}

fn tray_image(has_unread: bool) -> Result<tauri::image::Image<'static>, image::ImageError> {
    let mut icon = image::load_from_memory(include_bytes!("../../assets/icon.png"))?
        .resize_exact(16, 16, image::imageops::FilterType::Lanczos3)
        .into_rgba8();

    if has_unread {
        for y in 1..7 {
            for x in 9..16 {
                let dx = x as i32 - 12;
                let dy = y as i32 - 4;
                if dx * dx + dy * dy <= 9 {
                    icon.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
                }
            }
        }
    }

    Ok(tauri::image::Image::new_owned(icon.into_raw(), 16, 16))
}

fn update_unread_badge(app: &AppHandle, title: &str) {
    let count = unread_count(title);
    if let Some(tray) = app.tray_by_id("messenger-tray") {
        match tray_image(count > 0) {
            Ok(icon) => {
                if let Err(error) = tray.set_icon(Some(icon)) {
                    eprintln!("Failed to update unread tray icon: {error}");
                }
            }
            Err(error) => eprintln!("Failed to create unread tray icon: {error}"),
        }

        let tooltip = match count {
            0 => "Messenger".to_string(),
            1 => "1 unread message".to_string(),
            _ => format!("{count} unread messages"),
        };
        if let Err(error) = tray.set_tooltip(Some(tooltip)) {
            eprintln!("Failed to update unread tray tooltip: {error}");
        }
    }
}

fn open_about_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("about") {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }

    let opener = app.clone();
    WebviewWindowBuilder::new(app, "about", WebviewUrl::App("about.html".into()))
        .title("About Messenger")
        .inner_size(400.0, 450.0)
        .resizable(false)
        .always_on_top(true)
        .on_new_window(move |url, _| {
            open_external(&opener, &url);
            tauri::webview::NewWindowResponse::Deny
        })
        .initialization_script(&format!(
            "document.addEventListener('DOMContentLoaded',()=>{{const v=document.getElementById('versionText');if(v)v.textContent='Version {}';}});",
            env!("CARGO_PKG_VERSION")
        ))
        .build()?;

    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "show" => show_main_window(app),
        "security" => {
            if let Err(error) = open_security_window(app) {
                eprintln!("Failed to open security settings: {error}");
            }
        }
        "about" => {
            if let Err(error) = open_about_window(app) {
                eprintln!("Failed to open About window: {error}");
            }
        }
        "autostart" => {
            let result = if app.autolaunch().is_enabled().unwrap_or(false) {
                app.autolaunch().disable()
            } else {
                app.autolaunch().enable()
            };
            if let Err(error) = result {
                eprintln!("Failed to update start-at-login setting: {error}");
            }
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn app_has_focused_window(app: &AppHandle) -> bool {
    for window in app.webview_windows().values() {
        match window.is_focused() {
            Ok(true) => return true,
            Ok(false) => {}
            Err(error) => {
                eprintln!("Could not check application window focus: {error}");
                return true;
            }
        }
    }
    false
}

fn main() {
    let builder = tauri::Builder::default()
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            if let WindowEvent::Focused(true) = event {
                let security = window.state::<SecurityManager>();
                security.set_app_focused(true);
                if let Err(error) = security.mark_activity() {
                    eprintln!("Could not update application activity: {error}");
                }
            }
        })
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let security = SecurityManager::load().map_err(|error| std::io::Error::other(error))?;
            let locked_on_startup = security.is_locked();
            app.manage(security);

            let start_at_login = app.autolaunch().is_enabled().unwrap_or(false);
            let show_item = MenuItem::with_id(app, "show", "Show App", true, None::<&str>)?;
            let security_item =
                MenuItem::with_id(app, "security", "Security Settings", true, None::<&str>)?;
            let about_item = MenuItem::with_id(app, "about", "About", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let separator = PredefinedMenuItem::separator(app)?;

            let tray_menu = if cfg!(target_os = "windows") {
                let autostart_item = CheckMenuItem::with_id(
                    app,
                    "autostart",
                    "Start with Windows",
                    true,
                    start_at_login,
                    None::<&str>,
                )?;
                Menu::with_items(
                    app,
                    &[
                        &autostart_item,
                        &separator,
                        &show_item,
                        &security_item,
                        &about_item,
                        &quit_item,
                    ],
                )?
            } else {
                Menu::with_items(
                    app,
                    &[
                        &show_item,
                        &security_item,
                        &about_item,
                        &separator,
                        &quit_item,
                    ],
                )?
            };

            let tray_menu_app = app.handle().clone();
            let tray_icon = tray_image(false)?;
            TrayIconBuilder::with_id("messenger-tray")
                .icon(tray_icon)
                .tooltip("Messenger")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |_tray, event| {
                    handle_menu_event(&tray_menu_app, event.id().as_ref());
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => show_main_window(tray.app_handle()),
                    _ => {}
                })
                .build(app)?;

            let opener = app.handle().clone();
            let navigation_opener = opener.clone();
            let main_opener = opener.clone();
            let title_app = app.handle().clone();
            let url = Url::parse(MESSENGER_URL).expect("Messenger URL is valid");
            let initial_url = if locked_on_startup {
                WebviewUrl::App("lock.html".into())
            } else {
                WebviewUrl::External(url)
            };
            let navigation_security = opener.clone();
            let popup_security = opener.clone();
            let main_window = WebviewWindowBuilder::new(app, "main", initial_url)
                .title("Messenger")
                .inner_size(1000.0, 800.0)
                .min_inner_size(800.0, 600.0)
                .resizable(true)
                .visible(true)
                .initialization_script(main_initialization_script())
                .on_navigation(move |url| {
                    let is_locked = navigation_security.state::<SecurityManager>().is_locked();
                    if should_allow_main_navigation(url, is_locked) {
                        true
                    } else if is_allowed_messenger_url(url) || is_local_app_origin(url) {
                        false
                    } else {
                        open_external(&navigation_opener, url);
                        false
                    }
                })
                .on_new_window(move |url, _| {
                    if popup_security.state::<SecurityManager>().is_locked() {
                        return tauri::webview::NewWindowResponse::Deny;
                    }
                    if url.as_str() == "about:blank" {
                        tauri::webview::NewWindowResponse::Allow
                    } else {
                        open_external(&main_opener, &url);
                        tauri::webview::NewWindowResponse::Deny
                    }
                })
                .on_document_title_changed(move |window, title| {
                    if let Err(error) = window.set_title(&title) {
                        eprintln!("Failed to update Messenger window title: {error}");
                    }
                    update_unread_badge(&title_app, &title);
                })
                .build()?;

            let monitor_url = Url::parse(MESSENGER_URL).expect("Messenger URL is valid");
            let monitor_opener = opener.clone();
            let message_monitor = WebviewWindowBuilder::new(
                app,
                "message-monitor",
                WebviewUrl::External(monitor_url),
            )
            .title("Messenger")
            .inner_size(1.0, 1.0)
            .visible(false)
            .initialization_script(message_monitor_initialization_script())
            .on_navigation(|url| is_allowed_messenger_url(url))
            .on_new_window(move |url, _| {
                open_external(&monitor_opener, &url);
                tauri::webview::NewWindowResponse::Deny
            })
            .build()?;

            let _ = message_monitor;
            main_window.set_focus()?;

            let timer_app = app.handle().clone();
            thread::spawn(move || loop {
                thread::sleep(Duration::from_secs(1));
                let focused = app_has_focused_window(&timer_app);
                let security = timer_app.state::<SecurityManager>();
                security.set_app_focused(focused);
                if security.should_auto_lock() {
                    if let Err(error) = lock_application(&timer_app) {
                        eprintln!("Could not automatically lock the application: {error}");
                    }
                }
            });
            Ok(())
        });

    builder
        .invoke_handler(tauri::generate_handler![
            get_lock_state,
            configure_application_lock,
            lock_application_now,
            unlock_application,
            return_to_messenger,
            record_lock_activity,
            update_lock_unread_count,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}

#[tauri::command]
fn get_lock_state(security: tauri::State<'_, SecurityManager>) -> Result<LockStatus, String> {
    security.status()
}

#[tauri::command]
fn configure_application_lock(
    security: tauri::State<'_, SecurityManager>,
    password: Option<String>,
    enabled: bool,
    timeout_seconds: u64,
    lock_on_startup: bool,
    lock_on_focus_loss: bool,
) -> Result<LockStatus, String> {
    security.configure(
        password.as_deref(),
        enabled,
        timeout_seconds,
        lock_on_startup,
        lock_on_focus_loss,
    )
}

#[tauri::command]
fn lock_application_now(app: AppHandle) -> Result<(), String> {
    lock_application(&app)
}

#[tauri::command]
fn unlock_application(
    app: AppHandle,
    security: tauri::State<'_, SecurityManager>,
    password: String,
) -> Result<(), String> {
    if let Err(error) = security.unlock(&password) {
        if !security.is_locked() {
            if let Err(recovery_error) = lock_application(&app) {
                eprintln!(
                    "Could not restore the lock screen after an unlock error: {recovery_error}"
                );
            }
        }
        return Err(error);
    }
    security.clear_unread_count()?;
    let _ = app.emit("lock-new-message", serde_json::json!({ "unreadCount": 0 }));
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Messenger window is unavailable".to_string())?;
    if let Err(error) = window.navigate(Url::parse(MESSENGER_URL).expect("Messenger URL is valid"))
    {
        if let Err(lock_error) = lock_application(&app) {
            eprintln!("Could not relock Messenger after navigation failed: {lock_error}");
        }
        return Err(format!(
            "Could not restore Messenger after unlocking: {error}"
        ));
    }
    if let Some(window) = app.get_webview_window("security") {
        if let Err(error) = window.close() {
            eprintln!("Could not close security settings after unlock: {error}");
        }
    }
    Ok(())
}

#[tauri::command]
fn return_to_messenger(
    app: AppHandle,
    security: tauri::State<'_, SecurityManager>,
) -> Result<(), String> {
    if security.is_locked() {
        return Err("Unlock the application before returning to Messenger".to_string());
    }
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Messenger window is unavailable".to_string())?;
    window
        .navigate(Url::parse(MESSENGER_URL).expect("Messenger URL is valid"))
        .map_err(|error| format!("Could not return to Messenger: {error}"))?;
    if let Some(window) = app.get_webview_window("security") {
        if let Err(error) = window.close() {
            eprintln!("Could not close security settings: {error}");
        }
    }
    Ok(())
}

#[tauri::command]
fn record_lock_activity(security: tauri::State<'_, SecurityManager>) -> Result<(), String> {
    security.mark_activity()
}

#[tauri::command]
fn update_lock_unread_count(
    app: AppHandle,
    security: tauri::State<'_, SecurityManager>,
    unread_count: u32,
) -> Result<(), String> {
    security.set_unread_count(unread_count)?;
    app.emit(
        "lock-new-message",
        serde_json::json!({ "unreadCount": unread_count.min(99) }),
    )
    .map_err(|error| format!("Could not notify the lock screen: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{
        is_allowed_messenger_url, is_local_app_page, should_allow_main_navigation, unread_count,
        Url,
    };

    #[test]
    fn keeps_only_messenger_and_message_login_facebook_pages_in_app() {
        assert!(is_allowed_messenger_url(
            &Url::parse("https://www.messenger.com/messages").unwrap()
        ));
        assert!(is_allowed_messenger_url(
            &Url::parse("https://www.facebook.com/checkpoint/").unwrap()
        ));
        assert!(!is_allowed_messenger_url(
            &Url::parse("https://www.facebook.com/watch").unwrap()
        ));
        assert!(!is_allowed_messenger_url(
            &Url::parse("http://messenger.com").unwrap()
        ));
        assert!(!is_allowed_messenger_url(
            &Url::parse("https://messenger.com.example.org").unwrap()
        ));
    }

    #[test]
    fn reads_unread_count_from_messenger_window_title() {
        assert_eq!(unread_count("(12) Messenger"), 12);
        assert_eq!(unread_count("Messenger"), 0);
        assert_eq!(unread_count("(messages) Messenger"), 0);
    }

    #[test]
    fn only_allows_the_requested_local_application_page() {
        assert!(is_local_app_page(
            &Url::parse("tauri://localhost/lock.html").unwrap(),
            "lock.html"
        ));
        assert!(is_local_app_page(
            &Url::parse("http://tauri.localhost/security.html").unwrap(),
            "security.html"
        ));
        assert!(!is_local_app_page(
            &Url::parse("tauri://localhost/about.html").unwrap(),
            "lock.html"
        ));
    }

    #[test]
    fn blocks_messenger_navigation_while_locked_and_lock_page_while_unlocked() {
        let messenger = Url::parse("https://www.messenger.com").unwrap();
        let lock_screen = Url::parse("tauri://localhost/lock.html").unwrap();

        assert!(!should_allow_main_navigation(&messenger, true));
        assert!(should_allow_main_navigation(&messenger, false));
        assert!(should_allow_main_navigation(&lock_screen, true));
        assert!(!should_allow_main_navigation(&lock_screen, false));
    }
}
