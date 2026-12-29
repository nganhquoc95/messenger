#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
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

fn main() {
    let builder = tauri::Builder::default()
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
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
            let start_at_login = app.autolaunch().is_enabled().unwrap_or(false);
            let show_item = MenuItem::with_id(app, "show", "Show App", true, None::<&str>)?;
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
                        &about_item,
                        &quit_item,
                    ],
                )?
            } else {
                Menu::with_items(app, &[&show_item, &about_item, &separator, &quit_item])?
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
            let title_app = app.handle().clone();
            let url = Url::parse(MESSENGER_URL).expect("Messenger URL is valid");
            let initialization_script = format!(
                "{}\n{}",
                include_str!("../generated/messenger-init.js"),
                include_str!("../generated/message-attention.js")
            );
            let main_window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Messenger")
                .inner_size(1000.0, 800.0)
                .min_inner_size(800.0, 600.0)
                .resizable(true)
                .visible(true)
                .initialization_script(initialization_script)
                .on_navigation(move |url| {
                    if is_allowed_messenger_url(url) {
                        true
                    } else {
                        open_external(&navigation_opener, url);
                        false
                    }
                })
                .on_new_window(move |url, _| {
                    if url.as_str() == "about:blank" {
                        tauri::webview::NewWindowResponse::Allow
                    } else {
                        open_external(&opener, &url);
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

            main_window.set_focus()?;
            Ok(())
        });

    builder
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_messenger_url, unread_count, Url};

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
}
