//! Helpers that turn the broker's C pointers into safe Rust values.

use std::ffi::{CStr, c_char, c_int};

/// Borrow a C string as `&str`. `None` for a null pointer or invalid UTF-8.
///
/// # Safety
///
/// `p` is null, or points to a NUL-terminated string that stays valid and unchanged for `'a`.
pub(super) unsafe fn opt_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    // SAFETY: not null, and the caller promises it's NUL-terminated and lives for 'a.
    let c_str = unsafe { CStr::from_ptr(p) };
    c_str.to_str().ok()
}

/// View a C array as a slice. Empty for a null pointer or a count <= 0.
///
/// # Safety
///
/// If `ptr` is non-null and `len > 0`, `ptr` points to `len` valid, initialized `T`s that live for `'a`.
pub(super) unsafe fn slice<'a, T>(ptr: *const T, len: c_int) -> &'a [T] {
    if ptr.is_null() || len <= 0 {
        return &[];
    }

    // SAFETY: checked non-null and len > 0. The caller promises the rest.
    unsafe { std::slice::from_raw_parts(ptr, len as usize) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn slice_of_null_is_empty() {
        let slice = unsafe { slice::<i32>(std::ptr::null(), 3) };
        assert!(slice.is_empty());
    }

    #[test]
    fn slice_with_negative_count_is_empty() {
        let slice = unsafe { slice::<i32>([5, 4].as_ptr(), -1) };
        assert!(slice.is_empty());
    }

    #[test]
    fn slice_of_real_array_has_its_contents() {
        let slice = unsafe { slice::<i32>([5, 4].as_ptr(), 2) };
        assert_eq!(slice, &[5, 4]);
    }

    #[test]
    fn null_is_none() {
        assert_eq!(unsafe { opt_str(std::ptr::null()) }, None);
    }

    #[test]
    fn valid_utf8_is_some() {
        let c = CString::new("bridge").unwrap();
        assert_eq!(unsafe { opt_str(c.as_ptr()) }, Some("bridge"));
    }

    #[test]
    fn invalid_utf8_is_none() {
        let c = CString::new(vec![0x68, 0xFF]).unwrap();
        assert_eq!(unsafe { opt_str(c.as_ptr()) }, None);
    }
}
