//! Where connection passwords live: never in SQLite or settings, never in a log.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::model::{DbError, DbErrorKind};

/// A password per connection id.
pub trait SecretStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<String>, DbError>;
    fn set(&self, id: &str, secret: &str) -> Result<(), DbError>;
    /// Removing a password that is not there is not an error.
    fn delete(&self, id: &str) -> Result<(), DbError>;
}

/// The Windows Credential Manager, one generic credential per connection (target `agent-console:db:<id>`).
pub struct KeyringStore;

impl KeyringStore {
    fn entry(id: &str) -> Result<keyring::Entry, DbError> {
        keyring::Entry::new_with_target(&format!("agent-console:db:{id}"), "agent-console", id)
            .map_err(secret_error)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, id: &str) -> Result<Option<String>, DbError> {
        match Self::entry(id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(secret_error(error)),
        }
    }

    fn set(&self, id: &str, secret: &str) -> Result<(), DbError> {
        Self::entry(id)?.set_password(secret).map_err(secret_error)
    }

    fn delete(&self, id: &str) -> Result<(), DbError> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(secret_error(error)),
        }
    }
}

// keyring's messages name the store and the limit, never the secret.
fn secret_error(error: keyring::Error) -> DbError {
    DbError::new(DbErrorKind::Secret, error.to_string())
}

/// In memory: tests and testing builds, which must never touch the real Credential Manager.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, id: &str) -> Result<Option<String>, DbError> {
        Ok(self.lock().get(id).cloned())
    }

    fn set(&self, id: &str, secret: &str) -> Result<(), DbError> {
        self.lock().insert(id.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), DbError> {
        self.lock().remove(id);
        Ok(())
    }
}

impl MemoryStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
