use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use serde::{Deserialize, Serialize};

const KEYRING_SERVICE: &str = "com.messenger.desktop";
const KEYRING_ACCOUNT: &str = "application-lock";
const MAX_PASSWORD_LENGTH: usize = 128;
const MAX_LOCKOUT_SECONDS: u64 = 300;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredSecurity {
    enabled: bool,
    locked: bool,
    timeout_seconds: u64,
    lock_on_startup: bool,
    lock_on_focus_loss: bool,
    password_hash: Option<String>,
    failed_attempts: u32,
    locked_until: u64,
}

impl Default for StoredSecurity {
    fn default() -> Self {
        Self {
            enabled: false,
            locked: false,
            timeout_seconds: 300,
            lock_on_startup: true,
            lock_on_focus_loss: false,
            password_hash: None,
            failed_attempts: 0,
            locked_until: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockStatus {
    pub enabled: bool,
    pub locked: bool,
    pub has_password: bool,
    pub last_activity_time: u64,
    pub timeout_seconds: u64,
    pub lock_on_startup: bool,
    pub lock_on_focus_loss: bool,
    pub unread_count: u32,
}

trait SecurityStore: Send + Sync {
    fn load(&self) -> Result<Option<StoredSecurity>, String>;
    fn save(&self, security: &StoredSecurity) -> Result<(), String>;
}

struct KeyringStore;

impl KeyringStore {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).map_err(|error| {
            format!("Could not open the operating system credential store: {error}")
        })
    }
}

impl SecurityStore for KeyringStore {
    fn load(&self) -> Result<Option<StoredSecurity>, String> {
        let entry = Self::entry()?;
        let value = match entry.get_password() {
            Ok(value) => value,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(error) => {
                return Err(format!(
                    "Could not read application security settings: {error}"
                ))
            }
        };

        serde_json::from_str(&value)
            .map(Some)
            .map_err(|error| format!("Stored application security settings are invalid: {error}"))
    }

    fn save(&self, security: &StoredSecurity) -> Result<(), String> {
        let value = serde_json::to_string(security)
            .map_err(|error| format!("Could not encode application security settings: {error}"))?;
        Self::entry()?
            .set_password(&value)
            .map_err(|error| format!("Could not save application security settings: {error}"))
    }
}

pub struct SecurityManager {
    data: Mutex<StoredSecurity>,
    store: Arc<dyn SecurityStore>,
    last_activity: Mutex<Instant>,
    last_activity_time: Mutex<u64>,
    unread_count: Mutex<u32>,
    app_focused: AtomicBool,
}

impl SecurityManager {
    pub fn load() -> Result<Self, String> {
        Self::load_with_store(Arc::new(KeyringStore))
    }

    fn load_with_store(store: Arc<dyn SecurityStore>) -> Result<Self, String> {
        let mut data = store.load()?.unwrap_or_default();
        if data.enabled && (data.lock_on_startup || data.locked) {
            data.locked = true;
            store.save(&data)?;
        } else {
            data.locked = false;
        }

        Ok(Self {
            data: Mutex::new(data),
            store,
            last_activity: Mutex::new(Instant::now()),
            last_activity_time: Mutex::new(unix_time()),
            unread_count: Mutex::new(0),
            app_focused: AtomicBool::new(true),
        })
    }

    pub fn status(&self) -> Result<LockStatus, String> {
        let data = self
            .data
            .lock()
            .map_err(|_| "Application security state is unavailable".to_string())?;
        let last_activity_time = *self
            .last_activity_time
            .lock()
            .map_err(|_| "Application activity state is unavailable".to_string())?;
        Ok(LockStatus {
            enabled: data.enabled,
            locked: data.enabled && data.locked,
            has_password: data.password_hash.is_some(),
            last_activity_time,
            timeout_seconds: data.timeout_seconds,
            lock_on_startup: data.lock_on_startup,
            lock_on_focus_loss: data.lock_on_focus_loss,
            unread_count: *self
                .unread_count
                .lock()
                .map_err(|_| "Application notification state is unavailable".to_string())?,
        })
    }

    pub fn set_unread_count(&self, unread_count: u32) -> Result<(), String> {
        let unread_count = unread_count.min(99);
        *self
            .unread_count
            .lock()
            .map_err(|_| "Application notification state is unavailable".to_string())? =
            unread_count;
        Ok(())
    }

    pub fn clear_unread_count(&self) -> Result<(), String> {
        self.set_unread_count(0)
    }

    pub fn is_locked(&self) -> bool {
        self.data
            .lock()
            .map(|data| data.enabled && data.locked)
            .unwrap_or(true)
    }

    pub fn configure(
        &self,
        password: Option<&str>,
        enabled: bool,
        timeout_seconds: u64,
        lock_on_startup: bool,
        lock_on_focus_loss: bool,
    ) -> Result<LockStatus, String> {
        if self.is_locked() {
            return Err("Unlock the application before changing security settings".to_string());
        }
        if !matches!(timeout_seconds, 0 | 60 | 300 | 600 | 900 | 1800) {
            return Err("Choose a supported automatic lock timeout".to_string());
        }

        let mut data = self
            .data
            .lock()
            .map_err(|_| "Application security state is unavailable".to_string())?;
        let mut updated = data.clone();
        updated.enabled = enabled;
        updated.timeout_seconds = timeout_seconds;
        updated.lock_on_startup = lock_on_startup;
        updated.lock_on_focus_loss = lock_on_focus_loss;

        if enabled {
            if let Some(password) = password {
                updated.password_hash = Some(hash_password(password)?);
            }
            if updated.password_hash.is_none() {
                return Err(
                    "Set a PIN or password before enabling the application lock".to_string()
                );
            }
        } else {
            updated.password_hash = None;
            updated.locked = false;
            updated.failed_attempts = 0;
            updated.locked_until = 0;
        }

        self.store.save(&updated)?;
        *data = updated;
        drop(data);
        self.status()
    }

    pub fn lock(&self) -> Result<bool, String> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| "Application security state is unavailable".to_string())?;
        if !data.enabled {
            return Err("Enable the application lock before locking".to_string());
        }
        if data.locked {
            return Ok(false);
        }

        let mut updated = data.clone();
        updated.locked = true;
        *data = updated.clone();
        self.store.save(&updated)?;
        Ok(true)
    }

    pub fn unlock(&self, password: &str) -> Result<(), String> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| "Application security state is unavailable".to_string())?;
        if !data.enabled || !data.locked {
            return Err("The application is not locked".to_string());
        }

        let now = unix_time_millis();
        if data.locked_until > now {
            let remaining_seconds = (data.locked_until - now + 999) / 1000;
            return Err(format!(
                "Too many failed attempts. Try again in {} seconds.",
                remaining_seconds
            ));
        }
        let stored_hash = data
            .password_hash
            .as_deref()
            .ok_or_else(|| "No application PIN or password is configured".to_string())?;
        let parsed_hash = PasswordHash::new(stored_hash)
            .map_err(|error| format!("Stored password hash is invalid: {error}"))?;

        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_err()
        {
            let mut updated = data.clone();
            updated.failed_attempts = updated.failed_attempts.saturating_add(1);
            let exponent = updated.failed_attempts.saturating_sub(1).min(9);
            let delay = 1u64.checked_shl(exponent).unwrap_or(MAX_LOCKOUT_SECONDS);
            let delay = delay.min(MAX_LOCKOUT_SECONDS);
            updated.locked_until = now.saturating_add(delay.saturating_mul(1000));
            *data = updated.clone();
            self.store.save(&updated)?;
            return Err(format!(
                "Incorrect PIN or password. Try again in {delay} seconds."
            ));
        }

        let mut updated = data.clone();
        updated.locked = false;
        updated.failed_attempts = 0;
        updated.locked_until = 0;
        self.store.save(&updated)?;
        *data = updated;
        drop(data);
        self.mark_activity()?;
        Ok(())
    }

    pub fn mark_activity(&self) -> Result<(), String> {
        if self.is_locked() {
            return Ok(());
        }
        *self
            .last_activity
            .lock()
            .map_err(|_| "Application activity state is unavailable".to_string())? = Instant::now();
        *self
            .last_activity_time
            .lock()
            .map_err(|_| "Application activity state is unavailable".to_string())? = unix_time();
        Ok(())
    }

    pub fn set_app_focused(&self, focused: bool) {
        self.app_focused.store(focused, Ordering::Relaxed);
    }

    pub fn should_auto_lock(&self) -> bool {
        let Ok(data) = self.data.lock() else {
            return true;
        };
        if !data.enabled || data.locked {
            return false;
        }

        let focused = self.app_focused.load(Ordering::Relaxed);
        if data.lock_on_focus_loss && !focused {
            return true;
        }
        if data.timeout_seconds == 0 {
            return !focused;
        }

        self.last_activity
            .lock()
            .map(|last_activity| {
                last_activity.elapsed() >= Duration::from_secs(data.timeout_seconds)
            })
            .unwrap_or(true)
    }
}

fn hash_password(password: &str) -> Result<String, String> {
    let length = password.chars().count();
    if !(4..=MAX_PASSWORD_LENGTH).contains(&length) {
        return Err("PIN or password must be between 4 and 128 characters".to_string());
    }

    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| format!("Could not secure the PIN or password: {error}"))
}

fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn unix_time_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::{SecurityManager, SecurityStore, StoredSecurity};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct MemoryStore(Mutex<Option<StoredSecurity>>);

    impl SecurityStore for MemoryStore {
        fn load(&self) -> Result<Option<StoredSecurity>, String> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn save(&self, security: &StoredSecurity) -> Result<(), String> {
            *self.0.lock().unwrap() = Some(security.clone());
            Ok(())
        }
    }

    #[test]
    fn configures_hash_and_unlocks_without_persisting_plaintext() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store.clone()).unwrap();
        manager
            .configure(Some("1234"), true, 300, true, false)
            .unwrap();
        manager.lock().unwrap();

        let saved = store.0.lock().unwrap().clone().unwrap();
        let hash = saved.password_hash.unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("1234"));
        assert!(manager.is_locked());

        manager.unlock("1234").unwrap();
        assert!(!manager.is_locked());
    }

    #[test]
    fn keeps_a_lock_across_restarts_even_when_startup_lock_is_off() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store.clone()).unwrap();
        manager
            .configure(Some("1234"), true, 300, false, false)
            .unwrap();
        manager.lock().unwrap();

        let restarted = SecurityManager::load_with_store(store).unwrap();
        assert!(restarted.is_locked());
    }

    #[test]
    fn applies_progressive_delay_after_an_incorrect_password() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store).unwrap();
        manager
            .configure(Some("1234"), true, 300, true, false)
            .unwrap();
        manager.lock().unwrap();

        let error = manager.unlock("wrong").unwrap_err();
        assert!(error.contains("Incorrect PIN or password"));
        assert!(manager
            .unlock("wrong")
            .unwrap_err()
            .contains("Too many failed attempts"));
    }

    #[test]
    fn locks_immediately_when_the_app_is_unfocused() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store).unwrap();
        manager
            .configure(Some("1234"), true, 0, true, false)
            .unwrap();

        assert!(!manager.should_auto_lock());
        manager.set_app_focused(false);
        assert!(manager.should_auto_lock());
    }

    #[test]
    fn changes_and_disables_the_pin() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store).unwrap();
        manager
            .configure(Some("first"), true, 300, false, false)
            .unwrap();
        manager.lock().unwrap();
        manager.unlock("first").unwrap();
        manager
            .configure(Some("second"), true, 300, false, false)
            .unwrap();
        manager.lock().unwrap();

        assert!(manager.unlock("first").is_err());
        std::thread::sleep(std::time::Duration::from_millis(1100));
        manager.unlock("second").unwrap();
        manager.configure(None, false, 300, false, false).unwrap();
        assert!(!manager.status().unwrap().enabled);
        assert!(!manager.status().unwrap().has_password);
    }

    #[test]
    fn locks_after_the_configured_idle_period() {
        let store = Arc::new(MemoryStore::default());
        let manager = SecurityManager::load_with_store(store).unwrap();
        manager
            .configure(Some("1234"), true, 60, false, false)
            .unwrap();

        assert!(!manager.should_auto_lock());
        *manager.last_activity.lock().unwrap() =
            std::time::Instant::now() - std::time::Duration::from_secs(61);
        assert!(manager.should_auto_lock());
    }

    #[test]
    fn refuses_security_changes_while_locked() {
        let manager = SecurityManager::load_with_store(Arc::new(MemoryStore::default())).unwrap();
        manager
            .configure(Some("1234"), true, 300, false, false)
            .unwrap();
        manager.lock().unwrap();

        assert!(manager.configure(None, false, 300, false, false).is_err());
        assert!(manager.is_locked());
    }

    #[test]
    fn exposes_only_a_bounded_unread_count() {
        let manager = SecurityManager::load_with_store(Arc::new(MemoryStore::default())).unwrap();
        manager.set_unread_count(123).unwrap();

        assert_eq!(manager.status().unwrap().unread_count, 99);
        manager.clear_unread_count().unwrap();
        assert_eq!(manager.status().unwrap().unread_count, 0);
    }
}
