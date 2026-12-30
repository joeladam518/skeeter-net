//! An in-memory store for unit tests.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::{CredentialRow, CredentialStore, StoreError};

/// Clones share the same rows, so a test can change them while the plugin holds the store.
#[derive(Clone, Default)]
pub(crate) struct FakeStore {
    pub rows: Rc<RefCell<HashMap<String, CredentialRow>>>,
    pub fail: Rc<RefCell<bool>>,
    /// Usernames whose row can't be read, while the database itself still works.
    pub bad_rows: Rc<RefCell<HashSet<String>>>,
    pub lookups: Rc<RefCell<u32>>,
    /// The `mosquitto_token_secrets` row. `fail` makes reading it fail too.
    pub secret: Rc<RefCell<Option<String>>>,
}

impl FakeStore {
    pub(crate) fn insert(&self, username: &str, row: CredentialRow) {
        self.rows.borrow_mut().insert(username.to_string(), row);
    }
}

impl CredentialStore for FakeStore {
    fn find_credential(&mut self, username: &str) -> Result<Option<CredentialRow>, StoreError> {
        *self.lookups.borrow_mut() += 1;
        if *self.fail.borrow() {
            return Err(StoreError::Query("fake failure".into()));
        }
        if self.bad_rows.borrow().contains(username) {
            return Err(StoreError::BadRow("fake bad row".into()));
        }
        Ok(self.rows.borrow().get(username).cloned())
    }

    fn token_secret(&mut self) -> Result<Option<String>, StoreError> {
        if *self.fail.borrow() {
            return Err(StoreError::Query("fake failure".into()));
        }
        Ok(self.secret.borrow().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64) -> CredentialRow {
        CredentialRow {
            id,
            password_hash: "0".repeat(64),
            acl_json: Some("[]".to_string()),
            enabled: true,
        }
    }

    #[test]
    fn finds_rows_and_fails_on_demand() {
        let mut store = FakeStore::default();
        store.insert("bridge", row(1));
        assert_eq!(store.find_credential("bridge").unwrap(), Some(row(1)));
        assert_eq!(store.find_credential("nobody").unwrap(), None);
        *store.fail.borrow_mut() = true;
        assert!(store.find_credential("bridge").is_err());
        assert_eq!(*store.lookups.borrow(), 3);
    }

    #[test]
    fn reads_the_secret_and_fails_on_demand() {
        let mut store = FakeStore::default();
        assert_eq!(store.token_secret().unwrap(), None);
        *store.secret.borrow_mut() = Some("fake-secret".into());
        assert_eq!(store.token_secret().unwrap().as_deref(), Some("fake-secret"));
        *store.fail.borrow_mut() = true;
        assert!(store.token_secret().is_err());
    }

    #[test]
    fn clones_share_the_same_rows() {
        let test_handle = FakeStore::default();
        let mut plugins_copy: Box<dyn CredentialStore> = Box::new(test_handle.clone());
        assert_eq!(plugins_copy.find_credential("bridge").unwrap(), None);
        test_handle.insert("bridge", row(1));
        assert_eq!(plugins_copy.find_credential("bridge").unwrap(), Some(row(1)));
        assert_eq!(*test_handle.lookups.borrow(), 2);
    }
}
