//! The three functions the broker looks up by name when it loads the plugin.

use std::ffi::{c_int, c_uint, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Mutex;

use super::bindings::*;
use super::broker::BrokerMatcher;
use super::callbacks::{self, Handle};
use super::cstr::{opt_str, slice};
use super::guard::guard;
use super::log;
use crate::clock::SystemClock;
use crate::config::{Config, DbDriver};
use crate::plugin::Plugin;
use crate::store::CredentialStore;

/// The generic callback signature every event uses.
type Callback = unsafe extern "C" fn(c_int, *mut c_void, *mut c_void) -> c_int;

/// Every event we handle. Init registers these and cleanup unregisters the same list.
const EVENTS: [(c_uint, Callback); 5] = [
    (MOSQ_EVT_BASIC_AUTH, callbacks::on_basic_auth),
    (MOSQ_EVT_ACL_CHECK, callbacks::on_acl_check),
    (MOSQ_EVT_DISCONNECT, callbacks::on_disconnect),
    (MOSQ_EVT_TICK, callbacks::on_tick),
    (MOSQ_EVT_RELOAD, callbacks::on_reload),
];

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
        let handle = match build(identifier, options) {
            Ok(handle) => handle,
            Err(e) => {
                log::error(&format!("not starting: {e}"));
                return MOSQ_ERR_INVAL;
            }
        };

        let raw = Box::into_raw(Box::new(handle));
        // SAFETY: checked non-null above. The broker hands this back to cleanup.
        unsafe { *userdata = raw.cast() };

        for (event, callback) in EVENTS {
            // SAFETY: a valid id, a callback with the generic signature, and userdata that lives until cleanup.
            let rc = unsafe {
                mosquitto_callback_register(identifier, event as c_int, Some(callback), ptr::null(), raw.cast())
            };
            if rc != MOSQ_ERR_SUCCESS {
                log::error(&format!("couldn't register the callback for event {event}: {rc}"));
                return rc;
            }
        }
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
        for (event, callback) in EVENTS {
            // SAFETY: the same id and callbacks init registered. Unregister before `handle` is freed.
            unsafe { mosquitto_callback_unregister(handle.pid, event as c_int, Some(callback), ptr::null()) };
        }
        log::info("unloaded");
        MOSQ_ERR_SUCCESS
    })
}

fn build(pid: *mut mosquitto_plugin_id_t, options: &[mosquitto_opt]) -> Result<Handle, String> {
    let pairs = read_options(options)?;
    let pairs = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let config = Config::from_pairs(pairs).map_err(|e| e.to_string())?;
    let password = match &config.db_password_file {
        Some(path) => Some(read_db_password(path)?),
        None => None,
    };
    let store = store_for(&config, password)?;
    log::info(&format!(
        "loaded: driver {:?}, revalidate every {}s, defer_unknown {}",
        config.db_driver, config.revalidate_interval, config.defer_unknown
    ));
    let db_password_file = config.db_password_file.clone();
    let plugin = Plugin::new(config, store, Box::new(BrokerMatcher), Box::new(SystemClock));
    Ok(Handle {
        pid,
        plugin: Mutex::new(plugin),
        db_password_file,
    })
}

pub(super) fn read_db_password(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(contents.trim().to_string()),
        Err(e) => Err(format!(
            "can't read plugin_opt_db_password_file {}: {e}",
            path.display()
        )),
    }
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

#[allow(unused_variables)] // `password` is unused when a feature is off.
fn store_for(config: &Config, password: Option<String>) -> Result<Box<dyn CredentialStore>, String> {
    match config.db_driver {
        DbDriver::MariaDb | DbDriver::MySql => {
            #[cfg(feature = "mysql")]
            return Ok(Box::new(crate::store::mysql::MySqlStore::new(
                &config.db_socket,
                &config.db_name,
                &config.db_user,
                password,
                &config.db_credentials_table,
                &config.db_token_secrets_table,
            )));
            #[cfg(not(feature = "mysql"))]
            return Err("this build has no MySQL or MariaDB support (the `mysql` feature)".into());
        }
        DbDriver::PgSql => {
            #[cfg(feature = "postgres")]
            return Ok(Box::new(crate::store::postgres::PgStore::new(
                &config.db_socket,
                &config.db_name,
                &config.db_user,
                &config.db_credentials_table,
                &config.db_token_secrets_table,
            )));
            #[cfg(not(feature = "postgres"))]
            return Err("this build has no PostgreSQL support (the `postgres` feature)".into());
        }
    }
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
