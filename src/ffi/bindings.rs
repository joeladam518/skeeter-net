//! Rust declarations of the Mosquitto C types, constants and functions we use.
//!
//! Hand-written for now. Later, build.rs generates this file from the real headers instead.

// Keep C's names so they match the headers, and allow declarations we don't use yet.
#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_int, c_long, c_uint, c_void};
use std::marker::{PhantomData, PhantomPinned};

// ---- Opaque types: we only ever hold pointers to these ----

/// A connected client. Owned by the broker.
#[repr(C)]
pub struct mosquitto {
    _data: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// The broker's handle for this plugin.
#[repr(C)]
pub struct mosquitto_plugin_id_t {
    _data: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// MQTT v5 properties. We never look inside.
#[repr(C)]
pub struct mosquitto_property {
    _data: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// One `plugin_opt_<key> <value>` line from mosquitto.conf.
#[repr(C)]
pub struct mosquitto_opt {
    pub key: *mut c_char,
    pub value: *mut c_char,
}

#[repr(C)]
pub struct mosquitto_evt_basic_auth {
    pub future: *mut c_void,
    pub client: *mut mosquitto,
    pub username: *mut c_char,
    pub password: *mut c_char,
    pub future2: [*mut c_void; 4],
}

#[repr(C)]
pub struct mosquitto_evt_acl_check {
    pub future: *mut c_void,
    pub client: *mut mosquitto,
    pub topic: *const c_char,
    pub payload: *const c_void,
    pub properties: *mut mosquitto_property,
    pub access: c_int,
    pub payloadlen: u32,
    pub qos: u8,
    pub retain: bool,
    pub future2: [*mut c_void; 4],
}

#[repr(C)]
pub struct mosquitto_evt_disconnect {
    pub future: *mut c_void,
    pub client: *mut mosquitto,
    pub reason: c_int,
    pub future2: [*mut c_void; 4],
}

#[repr(C)]
pub struct mosquitto_evt_tick {
    pub future: *mut c_void,
    pub now_ns: c_long,
    pub next_ns: c_long,
    pub now_s: i64,
    pub next_s: i64,
    pub future2: [*mut c_void; 4],
}

#[repr(C)]
pub struct mosquitto_evt_reload {
    pub future: *mut c_void,
    pub options: *mut mosquitto_opt,
    pub option_count: c_int,
    pub future2: [*mut c_void; 4],
}

/// Every callback has this signature. `None` is a null function pointer.
pub type MOSQ_FUNC_generic_callback =
    Option<unsafe extern "C" fn(c_int, *mut c_void, *mut c_void) -> c_int>;

// ---- Constants, with the same types bindgen will give them ----

pub const MOSQ_ERR_SUCCESS: c_int = 0;
pub const MOSQ_ERR_INVAL: c_int = 3;
pub const MOSQ_ERR_AUTH: c_int = 11;
pub const MOSQ_ERR_ACL_DENIED: c_int = 12;
pub const MOSQ_ERR_UNKNOWN: c_int = 13;
pub const MOSQ_ERR_PLUGIN_DEFER: c_int = 17;

pub const MOSQ_EVT_RELOAD: c_uint = 1;
pub const MOSQ_EVT_ACL_CHECK: c_uint = 2;
pub const MOSQ_EVT_BASIC_AUTH: c_uint = 3;
pub const MOSQ_EVT_TICK: c_uint = 9;
pub const MOSQ_EVT_DISCONNECT: c_uint = 10;

pub const MOSQ_ACL_READ: u32 = 0x01;
pub const MOSQ_ACL_WRITE: u32 = 0x02;
pub const MOSQ_ACL_SUBSCRIBE: u32 = 0x04;
pub const MOSQ_ACL_UNSUBSCRIBE: u32 = 0x08;

pub const MOSQ_LOG_INFO: u32 = 1 << 0;
pub const MOSQ_LOG_NOTICE: u32 = 1 << 1;
pub const MOSQ_LOG_WARNING: u32 = 1 << 2;
pub const MOSQ_LOG_ERR: u32 = 1 << 3;
pub const MOSQ_LOG_DEBUG: u32 = 1 << 4;

// ---- Functions the broker provides ----

unsafe extern "C" {
    pub fn mosquitto_callback_register(
        identifier: *mut mosquitto_plugin_id_t,
        event: c_int,
        cb_func: MOSQ_FUNC_generic_callback,
        event_data: *const c_void,
        userdata: *mut c_void,
    ) -> c_int;

    pub fn mosquitto_callback_unregister(
        identifier: *mut mosquitto_plugin_id_t,
        event: c_int,
        cb_func: MOSQ_FUNC_generic_callback,
        event_data: *const c_void,
    ) -> c_int;

    pub fn mosquitto_log_printf(level: c_int, fmt: *const c_char, ...);

    pub fn mosquitto_client_id(client: *const mosquitto) -> *const c_char;
}

#[cfg(test)]
mod layout {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn opt_matches_c() {
        assert_eq!(size_of::<mosquitto_opt>(), 16);
        assert_eq!(offset_of!(mosquitto_opt, value), 8);
    }

    #[test]
    fn basic_auth_matches_c() {
        assert_eq!(size_of::<mosquitto_evt_basic_auth>(), 64);
        assert_eq!(offset_of!(mosquitto_evt_basic_auth, client), 8);
        assert_eq!(offset_of!(mosquitto_evt_basic_auth, username), 16);
        assert_eq!(offset_of!(mosquitto_evt_basic_auth, password), 24);
        assert_eq!(offset_of!(mosquitto_evt_basic_auth, future2), 32);
    }

    #[test]
    fn acl_check_matches_c() {
        assert_eq!(size_of::<mosquitto_evt_acl_check>(), 88);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, topic), 16);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, access), 40);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, payloadlen), 44);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, qos), 48);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, retain), 49);
        assert_eq!(offset_of!(mosquitto_evt_acl_check, future2), 56);
    }

    #[test]
    fn disconnect_matches_c() {
        assert_eq!(size_of::<mosquitto_evt_disconnect>(), 56);
        assert_eq!(offset_of!(mosquitto_evt_disconnect, reason), 16);
        assert_eq!(offset_of!(mosquitto_evt_disconnect, future2), 24);
    }

    #[test]
    fn tick_matches_c() {
        assert_eq!(size_of::<mosquitto_evt_tick>(), 72);
        assert_eq!(offset_of!(mosquitto_evt_tick, now_s), 24);
        assert_eq!(offset_of!(mosquitto_evt_tick, next_s), 32);
        assert_eq!(offset_of!(mosquitto_evt_tick, future2), 40);
    }

    #[test]
    fn reload_matches_c() {
        assert_eq!(size_of::<mosquitto_evt_reload>(), 56);
        assert_eq!(offset_of!(mosquitto_evt_reload, options), 8);
        assert_eq!(offset_of!(mosquitto_evt_reload, option_count), 16);
        assert_eq!(offset_of!(mosquitto_evt_reload, future2), 24);
    }
}
