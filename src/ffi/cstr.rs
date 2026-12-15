//! Helpers that turn the broker's C pointers into safe Rust values.

use std::ffi::c_int;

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
}
