//! The three functions the broker looks up by name when it loads the plugin.

use std::ffi::{c_int, c_void};

use super::bindings::{MOSQ_ERR_SUCCESS, mosquitto_opt, mosquitto_plugin_id_t};
use super::cstr::slice;

/// Tell the broker which plugin API versions we speak. We only speak v5.
///
/// # Safety
///
/// `versions` is null or points to `count` valid ints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_version(count: c_int, versions: *const c_int) -> c_int {
    // SAFETY: the broker passes null or an array of `count` ints. `slice` handles null and count <= 0.
    let versions = unsafe { slice(versions, count) };
    if versions.contains(&5) { 5 } else { -1 }
}

/// Called once when the broker loads the plugin.
///
/// # Safety
///
/// Called by the broker only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_init(
    _identifier: *mut mosquitto_plugin_id_t,
    _userdata: *mut *mut c_void,
    _options: *mut mosquitto_opt,
    _option_count: c_int,
) -> c_int {
    MOSQ_ERR_SUCCESS
}

/// Called once when the broker shuts down.
///
/// # Safety
///
/// Called by the broker only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_cleanup(
    _userdata: *mut c_void,
    _options: *mut mosquitto_opt,
    _option_count: c_int,
) -> c_int {
    MOSQ_ERR_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_v5_when_offered() {
        let offered = [5, 4, 3, 2];
        assert_eq!(unsafe { mosquitto_plugin_version(4, offered.as_ptr()) }, 5);
    }

    #[test]
    fn refuses_when_v5_is_missing() {
        let offered = [4, 3];
        assert_eq!(unsafe { mosquitto_plugin_version(2, offered.as_ptr()) }, -1);
    }

    #[test]
    fn refuses_null() {
        assert_eq!(unsafe { mosquitto_plugin_version(3, std::ptr::null()) }, -1);
    }

    #[test]
    fn refuses_zero_count() {
        let offered = [5];
        assert_eq!(unsafe { mosquitto_plugin_version(0, offered.as_ptr()) }, -1);
    }
}
