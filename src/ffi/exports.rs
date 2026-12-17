//! The three functions the broker looks up by name when it loads the plugin.

use super::bindings::{MOSQ_ERR_INVAL, MOSQ_ERR_SUCCESS, MOSQ_ERR_UNKNOWN, mosquitto_opt, mosquitto_plugin_id_t};
use super::cstr::{opt_str, slice};
use super::guard::guard;
use std::ffi::{c_int, c_void};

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
/// Called by the broker only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mosquitto_plugin_init(
    _identifier: *mut mosquitto_plugin_id_t,
    _userdata: *mut *mut c_void,
    options: *mut mosquitto_opt,
    option_count: c_int,
) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || {
        // SAFETY: the broker passes `option_count` options that live until cleanup.
        let options = unsafe { slice(options, option_count) };

        let Ok(_pairs) = read_options(options) else {
            return MOSQ_ERR_INVAL;
        };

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
    _userdata: *mut c_void,
    _options: *mut mosquitto_opt,
    _option_count: c_int,
) -> c_int {
    guard(MOSQ_ERR_UNKNOWN, || MOSQ_ERR_SUCCESS)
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
