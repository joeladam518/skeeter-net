//! The broker's events → core decisions → return codes.

use std::ffi::{c_int, c_void};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use super::bindings::*;
use super::broker::client_id;
use super::cstr::opt_str;
use super::guard::guard;
use super::{broker, log};
use crate::acl::Op;
use crate::decision::Decision;
use crate::plugin::{ClientKey, Login, Plugin};

fn auth_code(d: Decision) -> c_int {
    match d {
        Decision::Allow => MOSQ_ERR_SUCCESS,
        Decision::Deny => MOSQ_ERR_AUTH,
        Decision::Defer => MOSQ_ERR_PLUGIN_DEFER,
    }
}

fn acl_code(d: Decision) -> c_int {
    match d {
        Decision::Allow => MOSQ_ERR_SUCCESS,
        Decision::Deny => MOSQ_ERR_ACL_DENIED,
        Decision::Defer => MOSQ_ERR_PLUGIN_DEFER,
    }
}

/// Everything behind the broker's `userdata` pointer.
pub(super) struct Handle {
    pub(super) pid: *mut mosquitto_plugin_id_t,
    pub(super) plugin: Mutex<Plugin>,
    /// Re-read on every reload. The broker passes no options then.
    pub(super) db_password_file: Option<PathBuf>,
}

impl Handle {
    /// The plugin, or `None` (deny) if a past panic poisoned the lock. Deny until restart.
    fn lock(&self) -> Option<MutexGuard<'_, Plugin>> {
        match self.plugin.lock() {
            Ok(plugin) => Some(plugin),
            Err(_) => {
                log::error("state lock poisoned by an earlier panic; denying. Restart the broker.");
                None
            }
        }
    }
}

/// Borrow the `Handle` behind a callback's userdata.
///
/// # Safety
///
/// `userdata` is null or the pointer `mosquitto_plugin_init` stored, and cleanup hasn't run.
unsafe fn handle<'a>(userdata: *mut c_void) -> Option<&'a Handle> {
    // SAFETY: the caller's promise. `as_ref` turns null into None.
    unsafe { (userdata as *const Handle).as_ref() }
}

pub(super) unsafe extern "C" fn on_basic_auth(_event: c_int, event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_AUTH, || {
        // SAFETY: registered with our Handle as userdata.
        let Some(h) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_AUTH;
        };
        let ed = event_data as *const mosquitto_evt_basic_auth;
        // SAFETY: for MOSQ_EVT_BASIC_AUTH, event_data points to a mosquitto_evt_basic_auth.
        let Some(ed) = (unsafe { ed.as_ref() }) else {
            return MOSQ_ERR_AUTH;
        };
        if ed.client.is_null() {
            return MOSQ_ERR_AUTH;
        }
        // SAFETY: a live client, during its callback.
        let Some(cid) = (unsafe { client_id(ed.client) }) else {
            return MOSQ_ERR_AUTH;
        };
        // SAFETY: the broker's strings, valid for this call. Null or non-UTF-8 become None, which denies.
        let (username, password) = unsafe { (opt_str(ed.username), opt_str(ed.password)) };
        let login = Login {
            key: ClientKey(ed.client as usize),
            client_id: &cid,
            username,
            password,
        };
        let Some(mut plugin) = h.lock() else {
            return MOSQ_ERR_AUTH;
        };
        auth_code(plugin.basic_auth(login))
    })
}

pub(super) unsafe extern "C" fn on_acl_check(_event: c_int, event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_ACL_DENIED, || {
        // SAFETY: registered with our Handle as userdata.
        let Some(h) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_ACL_DENIED;
        };
        let ed = event_data as *const mosquitto_evt_acl_check;
        // SAFETY: for MOSQ_EVT_ACL_CHECK, event_data points to a mosquitto_evt_acl_check.
        let Some(ed) = (unsafe { ed.as_ref() }) else {
            return MOSQ_ERR_ACL_DENIED;
        };
        // No client to look up. Deny here, or key 0 would find no state and defer.
        if ed.client.is_null() {
            return MOSQ_ERR_ACL_DENIED;
        }
        // SAFETY: the broker's topic string, valid for this call.
        let Some(topic) = (unsafe { opt_str(ed.topic) }) else {
            return MOSQ_ERR_ACL_DENIED;
        };
        let key = ClientKey(ed.client as usize);
        let op = Op::from_access(ed.access);
        let Some(plugin) = h.lock() else {
            return MOSQ_ERR_ACL_DENIED;
        };
        acl_code(plugin.acl_check(key, op, topic))
    })
}

/// MOSQ_EVT_DISCONNECT: the connection is gone, so its state goes too.
pub(super) unsafe extern "C" fn on_disconnect(_event: c_int, event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        // SAFETY: registered with our Handle as userdata.
        let Some(h) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_UNKNOWN;
        };
        let ed = event_data as *const mosquitto_evt_disconnect;
        // SAFETY: for MOSQ_EVT_DISCONNECT, event_data points to a mosquitto_evt_disconnect.
        let Some(ed) = (unsafe { ed.as_ref() }) else {
            return MOSQ_ERR_UNKNOWN;
        };
        if ed.client.is_null() {
            return MOSQ_ERR_UNKNOWN;
        }
        // SAFETY: ed.client is the live client this event is about.
        let id = unsafe { client_id(ed.client) };
        log::debug(&format!("client {} disconnected", id.as_deref().unwrap_or("(no id)")));
        if let Some(mut plugin) = h.lock() {
            plugin.disconnect(ClientKey(ed.client as usize));
        }
        MOSQ_ERR_SUCCESS
    })
}

pub(super) unsafe extern "C" fn on_tick(_event: c_int, _event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        // SAFETY: registered with our Handle as userdata.
        let Some(h) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_UNKNOWN;
        };
        // Decide under the lock...
        let kicks = match h.lock() {
            Some(mut plugin) => plugin.tick(),
            None => return MOSQ_ERR_UNKNOWN,
        }; // ...the guard is dropped here...
        for k in &kicks {
            // ...then act. Each kick may run on_disconnect, which locks.
            broker::kick(k);
        }
        MOSQ_ERR_SUCCESS
    })
}

/// MOSQ_EVT_RELOAD (SIGHUP): a fresh database password and an immediate secret check.
pub(super) unsafe extern "C" fn on_reload(_event: c_int, _event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        // SAFETY: registered with our Handle as userdata.
        let Some(h) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_UNKNOWN;
        };
        // Read the file before locking: file I/O doesn't need the plugin.
        let password = match &h.db_password_file {
            None => None,
            Some(path) => match super::exports::read_db_password(path) {
                Ok(password) => Some(password),
                Err(e) => {
                    log::error(&format!("reload: keeping the old database password: {e}"));
                    None
                }
            },
        };
        // Decide under the lock, then kick without it: a kick re-enters the plugin through the disconnect callback.
        let kicks = match h.lock() {
            Some(mut plugin) => plugin.reload(password),
            None => return MOSQ_ERR_UNKNOWN,
        };
        for k in &kicks {
            broker::kick(k);
        }
        log::info("reloaded");
        MOSQ_ERR_SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr;
    use std::rc::Rc;

    use super::super::broker::fake;
    use super::*;
    use crate::acl::RustMatcher;
    use crate::clock::fake::FakeClock;
    use crate::config::Config;
    use crate::config::tests::minimal;
    use crate::plugin::Kick;
    use crate::secret::tests::TEST_SECRET;
    use crate::store::CredentialRow;
    use crate::store::fake::FakeStore;

    const BRIDGE: ClientKey = ClientKey(1);
    const SENSOR: ClientKey = ClientKey(2);

    /// A handle with two password clients logged in: `bridge` and `sensor`.
    fn two_clients() -> (Handle, FakeStore) {
        let store = FakeStore::default();
        *store.secret.borrow_mut() = Some(TEST_SECRET.to_string());
        let mut plugin = Plugin::new(
            Config::from_pairs(minimal()).unwrap(),
            Box::new(store.clone()),
            Box::new(RustMatcher),
            Box::new(FakeClock::at(1000)),
        );
        for (key, username, client_id) in [(BRIDGE, "bridge", "bridge-1"), (SENSOR, "sensor", "sensor-1")] {
            let row = CredentialRow {
                id: key.0 as i64,
                password_hash: crate::password::tests::hash("pw"),
                acl_json: Some(r#"[{"pattern":"home/#","access":"write"}]"#.to_string()),
                enabled: true,
            };
            store.insert(username, row);
            let login = Login {
                key,
                client_id,
                username: Some(username),
                password: Some("pw"),
            };
            assert_eq!(plugin.basic_auth(login), Decision::Allow);
        }
        let handle = Handle {
            pid: ptr::null_mut(),
            plugin: Mutex::new(plugin),
            db_password_file: None,
        };
        (handle, store)
    }

    fn disable_everyone(store: &FakeStore) {
        for row in store.rows.borrow_mut().values_mut() {
            row.enabled = false;
        }
    }

    fn userdata(h: &Handle) -> *mut c_void {
        ptr::from_ref(h).cast_mut().cast()
    }

    /// Fire a tick, as the broker would.
    fn tick(userdata: *mut c_void) -> c_int {
        // SAFETY: every test passes null or a `Handle` that outlives the call. `on_tick` ignores event_data.
        unsafe { on_tick(MOSQ_EVT_TICK as c_int, ptr::null_mut(), userdata) }
    }

    /// What `key` gets when it writes to a topic its ACL allows. `Defer` means the plugin forgot the client.
    fn write_check(h: &Handle, key: ClientKey) -> Decision {
        h.lock().unwrap().acl_check(key, Some(Op::Write), "home/temp")
    }

    fn both_kicked() -> Vec<(Kick, bool)> {
        vec![
            (Kick::ClientId("bridge-1".into()), false),
            (Kick::ClientId("sensor-1".into()), false),
        ]
    }

    #[test]
    fn test_auth_code() {
        assert_eq!(auth_code(Decision::Allow), 0); // MOSQ_ERR_SUCCESS
        assert_eq!(auth_code(Decision::Deny), 11); // MOSQ_ERR_AUTH
        assert_eq!(auth_code(Decision::Defer), 17); // MOSQ_ERR_PLUGIN_DEFER
    }

    #[test]
    fn test_acl_code() {
        assert_eq!(acl_code(Decision::Allow), 0); // MOSQ_ERR_SUCCESS
        assert_eq!(acl_code(Decision::Deny), 12); // MOSQ_ERR_ACL_DENIED
        assert_eq!(acl_code(Decision::Defer), 17); // MOSQ_ERR_PLUGIN_DEFER
    }

    /// The deadlock test. For a plain MQTT client the broker runs DISCONNECT inside the kick, and
    /// `on_disconnect` locks. If `on_tick` still held the lock there, the broker would hang forever.
    #[test]
    fn an_acl_check_without_a_client_is_denied() {
        let (h, _store) = two_clients();
        // SAFETY: all-zero is valid for this struct of pointers and ints.
        let mut event: mosquitto_evt_acl_check = unsafe { std::mem::zeroed() };
        event.topic = c"home/temp".as_ptr().cast_mut();
        // SAFETY: a live event and Handle.
        let code = unsafe { on_acl_check(MOSQ_EVT_ACL_CHECK as c_int, (&raw mut event).cast(), userdata(&h)) };
        assert_eq!(code, MOSQ_ERR_ACL_DENIED);
    }

    #[test]
    fn on_tick_releases_the_lock_before_it_kicks() {
        let (h, store) = two_clients();
        disable_everyone(&store);
        let userdata = userdata(&h);
        let lock_was_free = Rc::new(RefCell::new(Vec::new()));

        fake::reset(MOSQ_ERR_SUCCESS);
        let seen = Rc::clone(&lock_was_free);
        fake::on_kick(move |kick| {
            // SAFETY: `h` outlives the tick below, the only thing that kicks.
            let Some(h) = (unsafe { handle(userdata) }) else {
                return;
            };
            // `try_lock` fails where `lock` would hang, so a broken `on_tick` fails this test instead of freezing it.
            let free = h.plugin.try_lock().is_ok();
            seen.borrow_mut().push(free);
            if !free {
                return;
            }
            let key = match kick {
                Kick::ClientId(id) if id == "bridge-1" => BRIDGE,
                _ => SENSOR,
            };
            // SAFETY: all-zero is valid for this struct of pointers and ints.
            let mut event: mosquitto_evt_disconnect = unsafe { std::mem::zeroed() };
            event.client = key.0 as *mut mosquitto;
            // SAFETY: a live event and Handle. The client pointer is only a key and is never read through.
            unsafe { on_disconnect(MOSQ_EVT_DISCONNECT as c_int, (&raw mut event).cast(), userdata) };
        });

        assert_eq!(tick(userdata), MOSQ_ERR_SUCCESS);

        assert_eq!(*lock_was_free.borrow(), vec![true, true]);
        assert_eq!(fake::calls(), both_kicked());
        assert_eq!(write_check(&h, BRIDGE), Decision::Defer);
        assert_eq!(write_check(&h, SENSOR), Decision::Defer);
    }

    #[test]
    fn on_tick_keeps_kicking_when_a_client_is_already_gone() {
        let (h, store) = two_clients();
        disable_everyone(&store);
        fake::reset(MOSQ_ERR_NOT_FOUND);

        assert_eq!(tick(userdata(&h)), MOSQ_ERR_SUCCESS);

        assert_eq!(fake::calls(), both_kicked());
    }

    #[test]
    fn on_tick_leaves_valid_clients_connected() {
        let (h, _store) = two_clients();
        fake::reset(MOSQ_ERR_SUCCESS);

        assert_eq!(tick(userdata(&h)), MOSQ_ERR_SUCCESS);

        assert_eq!(fake::calls(), vec![]);
        assert_eq!(write_check(&h, BRIDGE), Decision::Allow);
        assert_eq!(write_check(&h, SENSOR), Decision::Allow);
    }

    #[test]
    fn on_tick_without_userdata_is_an_error() {
        fake::reset(MOSQ_ERR_SUCCESS);

        assert_eq!(tick(ptr::null_mut()), MOSQ_ERR_UNKNOWN);

        assert_eq!(fake::calls(), vec![]);
    }

    #[test]
    fn on_tick_with_a_poisoned_lock_is_an_error_and_kicks_no_one() {
        let (h, store) = two_clients();
        disable_everyone(&store);
        fake::reset(MOSQ_ERR_SUCCESS);
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            let _plugin = h.plugin.lock().unwrap();
            panic!("poison the lock");
        }));
        assert!(panicked.is_err());

        assert_eq!(tick(userdata(&h)), MOSQ_ERR_UNKNOWN);

        assert_eq!(fake::calls(), vec![]);
    }
}
