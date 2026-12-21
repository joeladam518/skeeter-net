//! The three functions the broker looks up by name when it loads the plugin.

use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::Mutex;

use super::bindings::*;
use super::cstr::{opt_str, slice};
use super::guard::guard;
use super::log;

/// Everything the plugin keeps between callbacks. The broker holds a pointer to it.
struct Handle {
    pid: *mut mosquitto_plugin_id_t,
    state: Mutex<State>,
}

/// Placeholder state for now: counts login attempts.
#[derive(Default)]
struct State {
    attempts: u64,
}

/// # Safety
///
/// `userdata` is null or the pointer `mosquitto_plugin_init` stored, and cleanup hasn't run.
unsafe fn handle<'a>(userdata: *mut c_void) -> Option<&'a Handle> {
    // SAFETY: the caller's promise. `as_ref` turns null into None.
    unsafe { (userdata as *const Handle).as_ref() }
}

/// Tell the broker which plugin API versions we speak. We only speak v5.
///
/// # Safety
///
/// `versions` is null or points to `count` valid ints.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_version(count: c_int, versions: *const c_int) -> c_int {
    guard(-1, || {
        // SAFETY: the broker passes null or an array of `count` ints. `slice` handles null and count <= 0.
        let versions = unsafe { slice(versions, count) };
        if versions.contains(&5) { 5 } else { -1 }
    })
}

/// Called once when the broker loads the plugin.
///
/// # Safety
///
/// Called by the broker only, once, with its plugin id and a place to store our userdata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_init(
    identifier: *mut mosquitto_plugin_id_t,
    userdata: *mut *mut c_void,
    options: *mut mosquitto_opt,
    option_count: c_int,
) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        if identifier.is_null() || userdata.is_null() {
            return MOSQ_ERR_INVAL;
        }
        // SAFETY: the broker passes `option_count` options that live until cleanup.
        let options = unsafe { slice(options, option_count) };
        let pairs = match read_options(options) {
            Ok(pairs) => pairs,
            Err(error) => {
                log::error(&format!("not starting: {error}"));
                return MOSQ_ERR_INVAL;
            }
        };
        for (key, _value) in &pairs {
            log::info(&format!("option {key}"));
        }
        let handle = Handle {
            pid: identifier,
            state: Mutex::new(State::default()),
        };
        let raw = Box::into_raw(Box::new(handle));
        // SAFETY: checked non-null above. The broker hands this back to cleanup.
        unsafe { *userdata = raw.cast() };

        // SAFETY: a valid id, a callback with the generic signature, and userdata that lives until cleanup.
        let return_code = unsafe {
            mosquitto_callback_register(
                identifier,
                MOSQ_EVT_BASIC_AUTH as c_int,
                Some(on_basic_auth),
                ptr::null(),
                raw.cast(),
            )
        };

        if return_code != MOSQ_ERR_SUCCESS {
            log::error(&format!("couldn't register the login callback: {return_code}"));
            return return_code;
        }

        log::info("loaded; denying everyone until auth is built");

        MOSQ_ERR_SUCCESS
    })
}

/// Called once when the broker shuts down.
///
/// # Safety
///
/// Called by the broker only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_cleanup(
    userdata: *mut c_void,
    _options: *mut mosquitto_opt,
    _option_count: c_int,
) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        if userdata.is_null() {
            return MOSQ_ERR_SUCCESS;
        }
        // SAFETY: init made this with Box::into_raw, and cleanup runs once.
        let handle = unsafe { Box::from_raw(userdata as *mut Handle) };
        // SAFETY: the same id and callback we registered. Unregister before `handle` is freed.
        unsafe {
            mosquitto_callback_unregister(
                handle.pid,
                MOSQ_EVT_BASIC_AUTH as c_int,
                Some(on_basic_auth),
                ptr::null(),
            )
        };

        log::info("unloaded");

        MOSQ_ERR_SUCCESS
    })
}

/// Login check. Denies everyone for now.
unsafe extern "C" fn on_basic_auth(_event: c_int, event_data: *mut c_void, userdata: *mut c_void) -> c_int {
    guard(MOSQ_ERR_AUTH, || {
        // SAFETY: userdata is the Handle we registered in init.
        let Some(handle) = (unsafe { handle(userdata) }) else {
            return MOSQ_ERR_AUTH;
        };
        let ed = event_data as *const mosquitto_evt_basic_auth;
        // SAFETY: for MOSQ_EVT_BASIC_AUTH, event_data points to a mosquitto_evt_basic_auth.
        let Some(ed) = (unsafe { ed.as_ref() }) else {
            return MOSQ_ERR_AUTH;
        };
        // SAFETY: the broker's string, valid for this call.
        let username = unsafe { opt_str(ed.username) };
        let Ok(mut state) = handle.state.lock() else {
            log::error("state lock poisoned; denying");
            return MOSQ_ERR_AUTH;
        };
        state.attempts += 1;
        log::info(&format!(
            "denying login #{} for {}",
            state.attempts,
            username.unwrap_or("<none>")
        ));
        MOSQ_ERR_AUTH
    })
}

/// Copy the broker's `plugin_opt_*` options into owned Rust strings.
///
/// The error names the key when it can, and never includes a value.
fn read_options(opts: &[mosquitto_opt]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::with_capacity(opts.len());

    for opt in opts {
        // SAFETY: the broker's option strings live until cleanup. We copy them right away.
        let key = unsafe { opt_str(opt.key) }.ok_or("an option key is missing or not UTF-8")?;
        // SAFETY: as above.
        let value = unsafe { opt_str(opt.value) }
            .ok_or_else(|| format!("plugin_opt_{key} is missing a value or is not UTF-8"))?;
        out.push((key.to_owned(), value.to_owned()));
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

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

    #[test]
    fn reads_options_into_owned_pairs() {
        let key = CString::new("db_driver").unwrap();
        let value = CString::new("mariadb").unwrap();
        let opts = [mosquitto_opt {
            key: key.as_ptr().cast_mut(),
            value: value.as_ptr().cast_mut(),
        }];
        let pairs = read_options(&opts).unwrap();
        assert_eq!(pairs, vec![("db_driver".to_string(), "mariadb".to_string())]);
    }

    #[test]
    fn a_bad_value_is_an_error_that_names_the_key_only() {
        let key = CString::new("db_password").unwrap();
        let value = CString::new(vec![b's', 0xFF]).unwrap();
        let opts = [mosquitto_opt {
            key: key.as_ptr().cast_mut(),
            value: value.as_ptr().cast_mut(),
        }];
        let err = read_options(&opts).unwrap_err();
        assert_eq!(err, "plugin_opt_db_password is missing a value or is not UTF-8");
    }
}
