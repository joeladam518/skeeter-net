//! All the plugin's state and every decision. Plain Rust: no pointers, no `unsafe`, fully unit-tested.

use std::collections::HashMap;

use crate::acl::{Acl, Op, TopicMatcher};
use crate::clock::Clock;
use crate::config::Config;
use crate::decision::Decision;
use crate::ffi::log;
use crate::password;
use crate::secret::{self, Secret};
use crate::store::{CredentialStore, StoreError};
use crate::token::{self, LEEWAY};

/// Which connection. The broker's `struct mosquitto *`, as a number. Never the client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ClientKey(pub usize);

/// How a client logged in, with what each kind needs later.
#[derive(Debug)]
enum Kind {
    Token {
        exp: u64,
        /// Revoking one user's tokens later would compare this. Nothing reads it yet.
        #[expect(dead_code, reason = "kept so per-user token revocation can be added later")]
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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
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

    /// A CONNECT with a username and password. The steps are in docs/how-it-works.md, in this order.
    pub(crate) fn basic_auth(&mut self, login: Login<'_>) -> Decision {
        // A connection that logs in again starts from nothing.
        self.clients.remove(&login.key);

        let Some(secret) = &self.secret else {
            log::info("denying login: no token secret");
            return Decision::Deny;
        };
        let (Some(username), Some(password)) = (login.username, login.password) else {
            return Decision::Deny;
        };

        if username.starts_with(&self.config.token_username_prefix) {
            let verified = token::verify(
                password,
                username,
                secret,
                &self.config.token_issuer,
                &self.config.token_audience,
            );
            return match verified {
                Ok(t) => {
                    let kind = Kind::Token { exp: t.exp, iat: t.iat };
                    self.remember(login.key, login.client_id, username, t.acl, kind);
                    Decision::Allow
                }
                Err(e) => {
                    log::info(&format!("denying token login for {username}: {e}"));
                    Decision::Deny
                }
            };
        }

        let row = match self.store.find_credential(username) {
            Ok(Some(row)) => row,
            Ok(None) if self.config.defer_unknown => return Decision::Defer,
            Ok(None) => {
                log::info(&format!("denying login for {username}: no such credential"));
                return Decision::Deny;
            }
            Err(e) => {
                log::error(&format!("denying login for {username}: {e}"));
                return Decision::Deny;
            }
        };
        if !row.enabled {
            log::info(&format!("denying login for {username}: credential disabled"));
            return Decision::Deny;
        }
        if !password::verify(password, &row.password_hash) {
            log::info(&format!("denying login for {username}: wrong password"));
            return Decision::Deny;
        }
        let acl = parse_acl(username, row.acl_json.as_deref());
        let kind = Kind::Password {
            credential_id: row.id,
            password_hash: row.password_hash,
        };
        self.remember(login.key, login.client_id, username, acl, kind);
        Decision::Allow
    }

    /// May this client do `op` on `topic`? Runs for every publish and every delivery, so it stays cheap.
    pub(crate) fn acl_check(&self, key: ClientKey, op: Option<Op>, topic: &str) -> Decision {
        if self.secret.is_none() {
            return Decision::Deny;
        }
        let Some(client) = self.clients.get(&key) else {
            return Decision::Defer;
        };
        if client.revoked {
            return Decision::Deny;
        }
        if let Kind::Token { exp, .. } = client.kind
            && self.clock.now() > exp + LEEWAY
        {
            return Decision::Deny;
        }
        match op {
            Some(op) if client.acl.allows(self.matcher.as_ref(), op, topic) => Decision::Allow,
            _ => Decision::Deny,
        }
    }

    /// The broker dropped this connection. Forget it.
    pub(crate) fn disconnect(&mut self, key: ClientKey) {
        self.clients.remove(&key);
    }

    /// Called on every MOSQ_EVT_TICK. Does real work once per `revalidate_interval`.
    pub(crate) fn tick(&mut self) -> Vec<Kick> {
        let now = self.clock.now();
        // A clock that stepped back is outside the range too, so it can't pause revocation.
        if let Some(last) = self.last_revalidate
            && (last..last + self.config.revalidate_interval).contains(&now)
        {
            return Vec::new();
        }
        self.last_revalidate = Some(now);

        let mut kicks = self.refresh_secret();
        if self.secret.is_some() {
            kicks.extend(self.revalidate_passwords());
        }
        // Two tabs of one user give the same kick twice. Sorting puts duplicates next to each other.
        kicks.sort();
        kicks.dedup();
        kicks
    }

    /// SIGHUP: use the new database password, if there is one, and check the secret now.
    pub(crate) fn reload(&mut self, db_password: Option<String>) -> Vec<Kick> {
        if db_password.is_some() {
            self.store.set_password(db_password);
        }
        let mut kicks = self.refresh_secret();
        kicks.sort();
        kicks.dedup();
        kicks
    }

    /// Step 1 of a tick: reread the secret's row and react to a change.
    fn refresh_secret(&mut self) -> Vec<Kick> {
        let read = self.store.token_secret();
        if let Err(e) = &read {
            log::warning(&format!("can't read the token secret, keeping the current one: {e}"));
        }
        // A failed read keeps the current secret, so nothing below sees a change.
        let new = secret::after_read(self.secret.clone(), read);
        let mut kicks = Vec::new();
        match (&self.secret, &new) {
            (Some(_), None) => {
                log::error("token secret missing; kicking every client and denying everything");
                kicks = self.revoke(|_| true, |c| Kick::ClientId(c.client_id.clone()));
            }
            (None, Some(s)) => {
                log::info(&format!("token secret present (kid {})", s.kid()));
            }
            (Some(old), Some(s)) if old.kid() != s.kid() => {
                log::info(&format!(
                    "token secret rotated (kid {} to {}); kicking token clients",
                    old.kid(),
                    s.kid()
                ));
                kicks = self.revoke(
                    |c| matches!(c.kind, Kind::Token { .. }),
                    |c| Kick::Username(c.username.clone()),
                );
            }
            _ => {}
        }
        self.secret = new;
        kicks
    }

    /// Step 2 of a tick: look up every connected password client's row again.
    fn revalidate_passwords(&mut self) -> Vec<Kick> {
        let mut kicks = Vec::new();
        for client in self.clients.values_mut() {
            let Kind::Password {
                credential_id,
                password_hash,
            } = &client.kind
            else {
                continue;
            };
            if client.revoked {
                continue;
            }
            match self.store.find_credential(&client.username) {
                Ok(Some(row)) if row.enabled && row.id == *credential_id && row.password_hash == *password_hash => {
                    client.acl = parse_acl(&client.username, row.acl_json.as_deref());
                }
                Ok(_) => {
                    log::info(&format!(
                        "credential {} was removed, disabled or changed; kicking",
                        client.username
                    ));
                    client.revoked = true;
                    kicks.push(Kick::ClientId(client.client_id.clone()));
                }
                Err(e) => {
                    // Keep every client on a database error, and retry at the next recheck.
                    log::warning(&format!("couldn't recheck {}: {e}", client.username));
                    // A stuck database would block the broker for one more timeout per client, so stop here.
                    // A bad row came from a working database, so the clients after it still get their check.
                    if !matches!(e, StoreError::BadRow(_)) {
                        break;
                    }
                }
            }
        }
        kicks
    }

    /// Mark every client `which` picks as revoked, and say how to kick each one.
    fn revoke(&mut self, which: impl Fn(&ClientState) -> bool, kick: impl Fn(&ClientState) -> Kick) -> Vec<Kick> {
        let mut kicks = Vec::new();
        for client in self.clients.values_mut().filter(|c| which(c)) {
            client.revoked = true;
            kicks.push(kick(client));
        }
        kicks
    }

    fn remember(&mut self, key: ClientKey, client_id: &str, username: &str, acl: Acl, kind: Kind) {
        let state = ClientState {
            username: username.to_string(),
            client_id: client_id.to_string(),
            acl,
            kind,
            revoked: false,
        };
        self.clients.insert(key, state);
    }

    #[cfg(test)]
    fn client_count(&self) -> usize {
        self.clients.len()
    }
}

/// A row's ACL. Missing or invalid JSON logs a warning and gives an empty ACL: logged in, but allowed nothing.
fn parse_acl(username: &str, json: Option<&str>) -> Acl {
    match json.map(Acl::parse) {
        Some(Ok(acl)) => acl,
        Some(Err(_)) | None => {
            log::warning(&format!(
                "credential {username} has no valid ACL; it can't read or write anything"
            ));
            Acl::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acl::RustMatcher;
    use crate::clock::fake::FakeClock;
    use crate::config::tests::minimal;
    use crate::secret::tests::TEST_SECRET;
    use crate::store::CredentialRow;
    use crate::store::fake::FakeStore;
    use crate::token::tests::{good_token, now};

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

    fn row(id: i64, password: &str, acl: &str, enabled: bool) -> CredentialRow {
        CredentialRow {
            id,
            password_hash: crate::password::tests::hash(password),
            acl_json: Some(acl.to_string()),
            enabled,
        }
    }

    fn login<'a>(key: usize, user: &'a str, pw: &'a str) -> Login<'a> {
        Login {
            key: ClientKey(key),
            client_id: "cid",
            username: Some(user),
            password: Some(pw),
        }
    }

    const BRIDGE_ACL: &str = r#"[{"pattern":"to/home/#","access":"read"},{"pattern":"home/#","access":"write"}]"#;

    /// FAKE: a second made-up secret, so tests can rotate.
    const OTHER_SECRET: &str = "another-fake-secret-only-for-unit-tests-1111";

    fn log_in_bridge(w: &mut World) {
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let logged_in = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(logged_in, Decision::Allow);
    }

    /// Change the bridge's row in the fake database, as the web app would.
    fn edit_bridge_row(w: &World, change: impl FnOnce(&mut CredentialRow)) {
        let mut rows = w.store.rows.borrow_mut();
        change(rows.get_mut("bridge").unwrap());
    }

    /// Client 1's answer for `op` on `topic`.
    fn check(w: &World, op: Op, topic: &str) -> Decision {
        w.plugin.acl_check(ClientKey(1), Some(op), topic)
    }

    #[test]
    fn a_new_plugin_has_no_clients_and_a_secret() {
        let w = world(&[]);
        assert_eq!(w.plugin.client_count(), 0);
        assert!(w.plugin.secret.is_some());
    }

    #[test]
    fn a_good_password_logs_in() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "pw")), Decision::Allow);
        assert_eq!(w.plugin.client_count(), 1);
    }

    #[test]
    fn a_bad_password_or_disabled_row_is_denied_never_deferred() {
        let mut w = world(&[("defer_unknown", "true")]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        w.store.insert("off", row(2, "pw", BRIDGE_ACL, false));
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "wrong")), Decision::Deny);
        assert_eq!(w.plugin.basic_auth(login(1, "off", "pw")), Decision::Deny);
        assert_eq!(w.plugin.client_count(), 0);
    }

    #[test]
    fn an_unknown_user_defers_only_with_defer_unknown() {
        let mut off = world(&[]);
        assert_eq!(off.plugin.basic_auth(login(1, "ghost", "pw")), Decision::Deny);
        let mut on = world(&[("defer_unknown", "true")]);
        assert_eq!(on.plugin.basic_auth(login(1, "ghost", "pw")), Decision::Defer);
    }

    #[test]
    fn a_database_error_denies() {
        let mut w = world(&[("defer_unknown", "true")]);
        *w.store.fail.borrow_mut() = true;
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "pw")), Decision::Deny);
    }

    #[test]
    fn missing_username_or_password_denies() {
        let mut w = world(&[]);
        let no_username = Login {
            key: ClientKey(1),
            client_id: "c",
            username: None,
            password: Some("pw"),
        };
        assert_eq!(w.plugin.basic_auth(no_username), Decision::Deny);
        let no_password = Login {
            key: ClientKey(1),
            client_id: "c",
            username: Some("bridge"),
            password: None,
        };
        assert_eq!(w.plugin.basic_auth(no_password), Decision::Deny);
    }

    #[test]
    fn a_token_login_never_touches_the_database() {
        let mut w = world(&[]);
        let t = good_token("web-42", now() + 3600);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", &t)), Decision::Allow);
        assert_eq!(*w.store.lookups.borrow(), 0);
        assert_eq!(w.plugin.client_count(), 1);
    }

    #[test]
    fn a_bad_token_is_denied_never_deferred() {
        let mut w = world(&[("defer_unknown", "true")]);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", "garbage")), Decision::Deny);
        assert_eq!(*w.store.lookups.borrow(), 0);
    }

    #[test]
    fn no_secret_denies_every_login() {
        let mut w = world(&[("defer_unknown", "true")]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        w.plugin.secret = None;
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "pw")), Decision::Deny);
        assert_eq!(w.plugin.basic_auth(login(1, "ghost", "pw")), Decision::Deny);
        let t = good_token("web-42", now() + 3600);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", &t)), Decision::Deny);
    }

    #[test]
    fn a_failed_login_forgets_the_old_state() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "pw")), Decision::Allow);
        assert_eq!(w.plugin.basic_auth(login(1, "bridge", "wrong")), Decision::Deny);
        assert_eq!(w.plugin.client_count(), 0);
    }

    #[test]
    fn a_password_client_follows_its_acl() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let logged_in = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Allow);
        assert_eq!(check(&w, Op::Write, "to/home/cmd"), Decision::Deny);
        assert_eq!(check(&w, Op::Read, "to/home/cmd"), Decision::Allow);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Deny);
    }

    #[test]
    fn a_token_client_follows_the_token_acl() {
        let mut w = world(&[]);
        let t = good_token("web-42", now() + 3600);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", &t)), Decision::Allow);

        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Allow);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
    }

    #[test]
    fn a_token_client_is_denied_once_exp_and_leeway_pass() {
        let mut w = world(&[]);
        let t = good_token("web-42", now() + 100);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", &t)), Decision::Allow);

        w.clock.advance(100 + LEEWAY);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Allow);

        w.clock.advance(1);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Deny);
    }

    #[test]
    fn an_unknown_client_defers() {
        let w = world(&[]);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Defer);
    }

    #[test]
    fn subscribe_is_always_allowed_and_unknown_access_denies() {
        let mut w = world(&[]);
        w.store.insert("empty", row(1, "pw", "[]", true));
        let logged_in = w.plugin.basic_auth(login(1, "empty", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        assert_eq!(check(&w, Op::Subscribe, "#"), Decision::Allow);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Deny);
        let unknown = w.plugin.acl_check(ClientKey(1), None, "home/temp");
        assert_eq!(unknown, Decision::Deny);
    }

    #[test]
    fn invalid_acl_json_logs_in_but_every_check_denies() {
        let mut w = world(&[]);
        w.store.insert("broken", row(1, "pw", "not json", true));
        let logged_in = w.plugin.basic_auth(login(1, "broken", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Deny);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
    }

    #[test]
    fn a_revoked_client_is_denied() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let logged_in = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        w.plugin.clients.get_mut(&ClientKey(1)).unwrap().revoked = true;
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
    }

    #[test]
    fn no_secret_denies_every_acl_check() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let logged_in = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        w.plugin.secret = None;
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
        let stranger = w.plugin.acl_check(ClientKey(9), Some(Op::Write), "home/temp");
        assert_eq!(stranger, Decision::Deny);
    }

    #[test]
    fn disconnect_forgets_the_client() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let logged_in = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(logged_in, Decision::Allow);

        w.plugin.disconnect(ClientKey(1));
        assert_eq!(w.plugin.client_count(), 0);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Defer);
    }

    #[test]
    fn a_takeovers_late_disconnect_keeps_the_new_connection() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        // The old connection (key 1), then the new one (key 2), both with client id "cid".
        let old = w.plugin.basic_auth(login(1, "bridge", "pw"));
        let new = w.plugin.basic_auth(login(2, "bridge", "pw"));
        assert_eq!((old, new), (Decision::Allow, Decision::Allow));

        // The old connection's DISCONNECT arrives after the new one logged in.
        w.plugin.disconnect(ClientKey(1));

        assert_eq!(w.plugin.client_count(), 1);
        let new_writes = w.plugin.acl_check(ClientKey(2), Some(Op::Write), "home/temp");
        assert_eq!(new_writes, Decision::Allow);
    }

    #[test]
    fn disconnecting_a_stranger_is_harmless() {
        let mut w = world(&[]);
        w.plugin.disconnect(ClientKey(9));
        assert_eq!(w.plugin.client_count(), 0);
    }

    #[test]
    fn the_tick_works_at_once_then_once_per_interval() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        assert_eq!(*w.store.lookups.borrow(), 1);

        w.plugin.tick();
        assert_eq!(*w.store.lookups.borrow(), 2);

        w.clock.advance(30);
        w.plugin.tick();
        assert_eq!(*w.store.lookups.borrow(), 2);

        w.clock.advance(30);
        w.plugin.tick();
        assert_eq!(*w.store.lookups.borrow(), 3);
    }

    #[test]
    fn disabling_a_row_kicks_by_client_id() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);

        edit_bridge_row(&w, |row| row.enabled = false);

        assert_eq!(w.plugin.tick(), vec![Kick::ClientId("cid".into())]);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
    }

    #[test]
    fn a_deleted_row_or_new_password_kicks() {
        let mut deleted = world(&[]);
        log_in_bridge(&mut deleted);
        deleted.store.rows.borrow_mut().remove("bridge");
        assert_eq!(deleted.plugin.tick(), vec![Kick::ClientId("cid".into())]);

        let mut renewed = world(&[]);
        log_in_bridge(&mut renewed);
        let new_hash = crate::password::tests::hash("new-pw");
        edit_bridge_row(&renewed, |row| row.password_hash = new_hash);
        assert_eq!(renewed.plugin.tick(), vec![Kick::ClientId("cid".into())]);
    }

    #[test]
    fn a_clock_that_steps_back_does_not_pause_the_tick() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        w.plugin.tick();

        *w.store.secret.borrow_mut() = None;
        w.clock.0.set(w.clock.0.get() - 6 * 3600);

        assert_eq!(w.plugin.tick(), vec![Kick::ClientId("cid".into())]);
    }

    #[test]
    fn a_changed_acl_applies_on_the_next_tick() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Deny);

        let read_only = r#"[{"pattern":"home/#","access":"read"}]"#;
        edit_bridge_row(&w, |row| row.acl_json = Some(read_only.into()));

        assert_eq!(w.plugin.tick(), vec![]);
        assert_eq!(check(&w, Op::Read, "home/temp"), Decision::Allow);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
    }

    #[test]
    fn rotating_the_secret_kicks_token_clients_once_by_username() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        let t = good_token("web-42", now() + 3600);
        assert_eq!(w.plugin.basic_auth(login(2, "web-42", &t)), Decision::Allow);
        assert_eq!(w.plugin.basic_auth(login(3, "web-42", &t)), Decision::Allow);

        *w.store.secret.borrow_mut() = Some(OTHER_SECRET.to_string());

        assert_eq!(w.plugin.tick(), vec![Kick::Username("web-42".into())]);
        assert_eq!(w.plugin.basic_auth(login(4, "web-42", &t)), Decision::Deny);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Allow);
    }

    #[test]
    fn losing_the_secret_kicks_everyone_and_denies_everything() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        let t = good_token("web-42", now() + 3600);
        let browser = Login {
            key: ClientKey(2),
            client_id: "browser",
            username: Some("web-42"),
            password: Some(&t),
        };
        assert_eq!(w.plugin.basic_auth(browser), Decision::Allow);

        *w.store.secret.borrow_mut() = None;

        let kicks = w.plugin.tick();
        let browser_kick = Kick::ClientId("browser".into());
        let bridge_kick = Kick::ClientId("cid".into());
        assert_eq!(kicks, vec![browser_kick, bridge_kick]);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Deny);
        let again = w.plugin.basic_auth(login(3, "bridge", "pw"));
        assert_eq!(again, Decision::Deny);
    }

    #[test]
    fn the_secret_coming_back_lets_logins_in_again() {
        let mut w = world(&[]);
        w.store.insert("bridge", row(1, "pw", BRIDGE_ACL, true));
        let saved = w.store.secret.borrow_mut().take();
        w.plugin.tick();
        let without = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(without, Decision::Deny);

        *w.store.secret.borrow_mut() = saved;
        w.clock.advance(60);
        assert_eq!(w.plugin.tick(), vec![]);
        let with = w.plugin.basic_auth(login(1, "bridge", "pw"));
        assert_eq!(with, Decision::Allow);
    }

    #[test]
    fn a_database_error_on_tick_keeps_the_client() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);

        *w.store.fail.borrow_mut() = true;

        assert_eq!(w.plugin.tick(), vec![]);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Allow);
    }

    /// Each failed lookup can block the broker for a full timeout, so a tick makes only one.
    #[test]
    fn a_database_error_stops_the_recheck_until_the_next_interval() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        assert_eq!(w.plugin.basic_auth(login(2, "bridge", "pw")), Decision::Allow);
        assert_eq!(w.plugin.basic_auth(login(3, "bridge", "pw")), Decision::Allow);
        assert_eq!(*w.store.lookups.borrow(), 3);

        *w.store.fail.borrow_mut() = true;
        assert_eq!(w.plugin.tick(), vec![]);
        assert_eq!(*w.store.lookups.borrow(), 4);
        assert_eq!(w.plugin.client_count(), 3);

        *w.store.fail.borrow_mut() = false;
        w.clock.advance(60);
        assert_eq!(w.plugin.tick(), vec![]);
        assert_eq!(*w.store.lookups.borrow(), 7);
    }

    /// If a bad row stopped the recheck, a revoked client after it would stay connected.
    #[test]
    fn a_bad_row_keeps_its_client_and_the_rest_are_still_checked() {
        let mut w = world(&[]);
        for (key, username) in [(1, "bad-1"), (2, "bad-2"), (3, "bad-3"), (4, "revoked")] {
            w.store.insert(username, row(key as i64, "pw", BRIDGE_ACL, true));
            let client = Login {
                client_id: username,
                ..login(key, username, "pw")
            };
            assert_eq!(w.plugin.basic_auth(client), Decision::Allow);
        }
        for username in ["bad-1", "bad-2", "bad-3"] {
            w.store.bad_rows.borrow_mut().insert(username.to_string());
        }
        w.store.rows.borrow_mut().get_mut("revoked").unwrap().enabled = false;
        *w.store.lookups.borrow_mut() = 0;

        assert_eq!(w.plugin.tick(), vec![Kick::ClientId("revoked".into())]);

        // The map's order is random. All four lookups prove that no bad row stopped the loop.
        assert_eq!(*w.store.lookups.borrow(), 4);
        assert_eq!(check(&w, Op::Write, "home/temp"), Decision::Allow);
    }

    #[test]
    fn an_empty_secret_is_a_missing_secret() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        *w.store.secret.borrow_mut() = Some("  \n".to_string());
        assert_eq!(w.plugin.tick(), vec![Kick::ClientId("cid".into())]);
        assert!(w.plugin.secret.is_none());
    }

    #[test]
    fn a_database_error_keeps_the_secret_in_memory() {
        let mut w = world(&[]);
        let t = good_token("web-42", now() + 3600);
        assert_eq!(w.plugin.basic_auth(login(1, "web-42", &t)), Decision::Allow);

        *w.store.fail.borrow_mut() = true;

        assert_eq!(w.plugin.tick(), vec![]);
        assert!(w.plugin.secret.is_some());
        assert_eq!(w.plugin.basic_auth(login(2, "web-42", &t)), Decision::Allow);
    }

    #[test]
    fn a_database_error_at_startup_means_no_secret_until_a_read_works() {
        let store = FakeStore::default();
        *store.secret.borrow_mut() = Some(TEST_SECRET.to_string());
        *store.fail.borrow_mut() = true;
        let mut plugin = Plugin::new(
            Config::from_pairs(minimal()).unwrap(),
            Box::new(store.clone()),
            Box::new(RustMatcher),
            Box::new(FakeClock::at(now())),
        );
        let t = good_token("web-42", now() + 3600);
        assert_eq!(plugin.basic_auth(login(1, "web-42", &t)), Decision::Deny);

        *store.fail.borrow_mut() = false;
        assert_eq!(plugin.tick(), vec![]);
        assert_eq!(plugin.basic_auth(login(1, "web-42", &t)), Decision::Allow);
    }

    #[test]
    fn reload_checks_the_secret_without_waiting_for_the_interval() {
        let mut w = world(&[]);
        log_in_bridge(&mut w);
        w.plugin.tick();

        *w.store.secret.borrow_mut() = None;

        // No time has passed, so a tick would do nothing...
        assert_eq!(w.plugin.tick(), vec![]);
        // ...but a reload checks at once.
        assert_eq!(w.plugin.reload(None), vec![Kick::ClientId("cid".into())]);
    }
}
