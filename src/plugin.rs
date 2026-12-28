//! All the plugin's state and every decision. Plain Rust: no pointers, no `unsafe`, fully unit-tested.

use std::collections::HashMap;

use crate::acl::{Acl, TopicMatcher};
use crate::clock::Clock;
use crate::config::Config;
use crate::ffi::log;
use crate::secret::{self, Secret};
use crate::store::CredentialStore;

/// Which connection. The broker's `struct mosquitto *`, as a number. Never the client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ClientKey(pub usize);

/// How a client logged in, with what each kind needs later.
#[derive(Debug)]
enum Kind {
    Token {
        exp: u64,
        /// Revoking one user's tokens later would compare this. Nothing reads it yet.
        iat: Option<u64>,
    },
    Password {
        credential_id: i64,
        password_hash: String,
    },
}

#[derive(Debug)]
struct ClientState {
    username: String,
    client_id: String,
    acl: Acl,
    kind: Kind,
    /// Set when a tick kicks it, until its DISCONNECT arrives.
    revoked: bool,
}

/// Something the broker must do after we've released our lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kick {
    ClientId(String),
    Username(String),
}

/// A CONNECT, in Rust types.
pub(crate) struct Login<'a> {
    pub key: ClientKey,
    pub client_id: &'a str,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
}

pub(crate) struct Plugin {
    config: Config,
    store: Box<dyn CredentialStore>,
    secret: Option<Secret>,
    matcher: Box<dyn TopicMatcher>,
    clock: Box<dyn Clock>,
    clients: HashMap<ClientKey, ClientState>,
    last_revalidate: Option<u64>,
}

impl Plugin {
    pub(crate) fn new(
        config: Config,
        mut store: Box<dyn CredentialStore>,
        matcher: Box<dyn TopicMatcher>,
        clock: Box<dyn Clock>,
    ) -> Plugin {
        let read = store.token_secret();
        if let Err(e) = &read {
            log::error(&format!("can't read the token secret: {e}"));
        }
        // Nothing in memory yet, so a failed read means no secret until a read works.
        let secret = secret::after_read(None, read);
        match &secret {
            Some(s) => log::info(&format!("token secret present (kid {})", s.kid())),
            None => log::error("token secret missing; denying every login and ACL check until it appears"),
        }
        Plugin {
            config,
            store,
            secret,
            matcher,
            clock,
            clients: HashMap::new(),
            last_revalidate: None,
        }
    }

    #[cfg(test)]
    fn client_count(&self) -> usize {
        self.clients.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acl::RustMatcher;
    use crate::clock::fake::FakeClock;
    use crate::config::tests::minimal;
    use crate::secret::tests::TEST_SECRET;
    use crate::store::fake::FakeStore;
    use crate::token::tests::now;

    /// A plugin built from fakes, plus the test's handles on those fakes.
    struct World {
        plugin: Plugin,
        store: FakeStore,
        clock: FakeClock,
    }

    fn world(extra: &[(&'static str, &'static str)]) -> World {
        let mut pairs = minimal();
        pairs.extend_from_slice(extra);
        let config = Config::from_pairs(pairs).unwrap();
        let store = FakeStore::default();
        *store.secret.borrow_mut() = Some(TEST_SECRET.to_string());
        let clock = FakeClock::at(now());
        let plugin = Plugin::new(
            config,
            Box::new(store.clone()),
            Box::new(RustMatcher),
            Box::new(clock.clone()),
        );
        World { plugin, store, clock }
    }

    #[test]
    fn a_new_plugin_has_no_clients_and_a_secret() {
        let w = world(&[]);
        assert_eq!(w.plugin.client_count(), 0);
        assert!(w.plugin.secret.is_some());
    }
}
