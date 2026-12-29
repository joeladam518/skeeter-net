//! The broker's events → core decisions → return codes.

use std::ffi::{c_int, c_void};
use std::sync::{Mutex, MutexGuard};

use super::bindings::*;
use super::broker::client_id;
use super::cstr::opt_str;
use super::guard::guard;
use super::log;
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
}

impl Handle {
    /// The plugin, or `None` (deny) if a past panic poisoned the lock. Decision D3: deny until restart.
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
        if let Some(mut plugin) = h.lock() {
            plugin.disconnect(ClientKey(ed.client as usize));
        }
        MOSQ_ERR_SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
