//! Checks that the generated bindings match the C layout of the broker's structs.

use super::bindings::*;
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
