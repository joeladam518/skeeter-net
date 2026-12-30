//! Logging through the broker. Always a literal "%s" format, with the message as the argument.

use std::ffi::{CString, c_int};

use super::bindings::{MOSQ_LOG_DEBUG, MOSQ_LOG_ERR, MOSQ_LOG_INFO, MOSQ_LOG_WARNING};

/// Log at DEBUG level. The broker shows these only with `log_type debug` or `all`.
pub(crate) fn debug(msg: &str) {
    emit(MOSQ_LOG_DEBUG as c_int, msg);
}

/// Log at INFO level.
pub(crate) fn info(msg: &str) {
    emit(MOSQ_LOG_INFO as c_int, msg);
}

/// Log at WARNING level.
pub(crate) fn warning(msg: &str) {
    emit(MOSQ_LOG_WARNING as c_int, msg);
}

/// Log at ERR level.
pub(crate) fn error(msg: &str) {
    emit(MOSQ_LOG_ERR as c_int, msg);
}

fn emit(level: c_int, msg: &str) {
    // A NUL inside the message would cut it short in C. Drop them.
    let line = format!("mosquitto-auth: {}", msg.replace('\0', ""));
    let Ok(c_line) = CString::new(line) else {
        return;
    };
    write(level, &c_line);
}

#[cfg(not(test))]
fn write(level: c_int, line: &CString) {
    // SAFETY: "%s" is a valid, NUL-terminated format with exactly one %s, and `line` is a valid
    // NUL-terminated string that outlives the call.
    unsafe { super::bindings::mosquitto_log_printf(level, c"%s".as_ptr(), line.as_ptr()) }
}

/// Unit tests have no broker to log to, so they print instead.
#[cfg(test)]
fn write(level: c_int, line: &CString) {
    eprintln!("[log {level}] {}", line.to_string_lossy());
}

#[cfg(test)]
mod tests {
    #[test]
    fn interior_nul_does_not_panic() {
        super::info("a\0b");
    }
}
