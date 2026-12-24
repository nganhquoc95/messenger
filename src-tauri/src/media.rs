use tauri::Url;
use tauri::webview::{PermissionKind, PermissionResponse};

const TRUSTED_HOSTNAMES: [&str; 2] = ["messenger.com", "facebook.com"];

/// Returns true only for HTTPS origins served by Messenger or Facebook.
pub fn is_trusted_app_origin(url: &Url) -> bool {
    url.scheme() == "https" && is_trusted_host(url.host_str().unwrap_or(""))
}

pub fn is_trusted_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    TRUSTED_HOSTNAMES
        .iter()
        .any(|trusted| host == *trusted || host.ends_with(&format!(".{trusted}")))
}

/// Decide how Tauri should handle a webview permission request.
///
/// Media access is only allowed for the real Messenger/Facebook origins; every
/// other origin is denied. Tauri still delegates the actual OS prompt to the
/// platform webview, so macOS/Windows privacy settings remain authoritative.
pub fn permission_response(
    kind: PermissionKind,
    url: &Url,
) -> PermissionResponse {
    match kind {
        PermissionKind::Camera | PermissionKind::Microphone => {
            if is_trusted_app_origin(url) {
                PermissionResponse::Allow
            } else {
                PermissionResponse::Deny
            }
        }
        _ => PermissionResponse::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(value: &str) -> Url {
        Url::parse(value).expect("valid url")
    }

    #[test]
    fn accepts_only_trusted_https_origins() {
        assert!(is_trusted_app_origin(&url("https://www.messenger.com/messages")));
        assert!(is_trusted_app_origin(&url("https://facebook.com/messages")));
        assert!(!is_trusted_app_origin(&url("http://messenger.com")));
        assert!(!is_trusted_app_origin(&url("https://messenger.com.evil.test")));
        assert!(!is_trusted_app_origin(&url("file:///messenger.com")));
        assert!(!is_trusted_app_origin(&url("https://evil.test/messenger.com")));
    }

    #[test]
    fn allows_media_only_for_trusted_origins() {
        let trusted = url("https://www.messenger.com");
        let untrusted = url("https://evil.test");

        assert!(matches!(
            permission_response(PermissionKind::Camera, &trusted),
            PermissionResponse::Allow
        ));
        assert!(matches!(
            permission_response(PermissionKind::Microphone, &trusted),
            PermissionResponse::Allow
        ));
        assert!(matches!(
            permission_response(PermissionKind::Camera, &untrusted),
            PermissionResponse::Deny
        ));
        assert!(matches!(
            permission_response(PermissionKind::Microphone, &untrusted),
            PermissionResponse::Deny
        ));
    }

    #[test]
    fn allows_other_permission_kinds_through_webview_defaults() {
        let trusted = url("https://www.messenger.com");

        assert!(matches!(
            permission_response(PermissionKind::Geolocation, &trusted),
            PermissionResponse::Default
        ));
        assert!(matches!(
            permission_response(PermissionKind::Notifications, &trusted),
            PermissionResponse::Default
        ));
    }
}