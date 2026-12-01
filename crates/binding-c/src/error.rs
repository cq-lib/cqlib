// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
//
// Any modifications or derivative works of this code must retain this
// copyright notice, and modified files need to carry a notice indicating
// that they have been altered from the originals.

//! Error codes, thread-local diagnostics, version metadata, and shared FFI utilities.

#![allow(dead_code)]

use std::any::Any;
use std::cell::RefCell;
use std::ffi::CString;
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Monotonically increasing C ABI compatibility version.
///
/// Exported as `#define CQLIB_ABI_VERSION 1` in `cqlib_c.h` and returned at
/// runtime by [`cqlib_abi_version`].
pub const CQLIB_ABI_VERSION: u32 = 1;

/// Status and error codes returned by C binding functions.
///
/// cbindgen:rename-all=QualifiedScreamingSnakeCase
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CqlibStatus {
    Ok = 0,
    NullPtr = -1,
    QubitOutOfBounds = -2,
    CircuitError = -3,
    ParseError = -4,
    IoError = -5,
    CompilerError = -6,
    SimulationError = -7,
    InvalidParam = -8,
}

/// Rust-side compatibility alias for existing internal callers.
pub use CqlibStatus as CqlibError;

struct LastError {
    code: i32,
    message: CString,
}

thread_local! {
    static LAST_ERROR: RefCell<Option<LastError>> = const { RefCell::new(None) };
}

/// Records the thread-local error code and message (replacing interior NUL
/// bytes with spaces so `CString` construction never fails) and returns `code`.
#[inline]
pub(crate) fn set_last_error(code: i32, message: impl Into<String>) -> i32 {
    let raw = message.into();
    let sanitized = if raw.as_bytes().contains(&0) {
        raw.replace('\0', " ")
    } else {
        raw
    };
    let message = CString::new(sanitized)
        .unwrap_or_else(|_| CString::new("error message encoding failure").unwrap());
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(LastError { code, message });
    });
    code
}

/// Records the thread-local error code and message and returns a NULL pointer.
#[inline]
pub(crate) fn set_last_error_ptr<T>(code: i32, message: impl Into<String>) -> *mut T {
    set_last_error(code, message);
    std::ptr::null_mut()
}

fn panic_payload_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        format!("panic isolated at FFI boundary: {s}")
    } else if let Some(s) = payload.downcast_ref::<String>() {
        format!("panic isolated at FFI boundary: {s}")
    } else {
        "panic isolated at FFI boundary".to_string()
    }
}

/// Returns the most recently recorded error code on the current thread, or
/// `CQLIB_STATUS_OK` (`0`) if no error has been recorded since thread start
/// or the last [`cqlib_clear_error`] call.
///
/// Follows POSIX `errno` semantics: successful calls do not clear a previously
/// recorded error. Callers should inspect this only after an API call reports
/// failure (negative status code or `NULL`), or call [`cqlib_clear_error`]
/// explicitly beforehand.
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_last_error_code() -> i32 {
    LAST_ERROR.with(|slot| slot.borrow().as_ref().map_or(0, |err| err.code))
}

/// Returns the most recently recorded UTF-8 diagnostic message on the current
/// thread, or `NULL` when no error is recorded.
///
/// The returned pointer is borrowed from thread-local storage owned by Cqlib;
/// it remains valid until the next error is recorded on the same thread,
/// [`cqlib_clear_error`] is called, or the thread exits. Callers MUST NOT free
/// the returned pointer.
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_last_error_message() -> *const c_char {
    LAST_ERROR.with(|slot| {
        slot.borrow()
            .as_ref()
            .map_or(std::ptr::null(), |err| err.message.as_ptr())
    })
}

/// Clears any recorded error code and message on the current thread.
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_clear_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Returns a static, human-readable ASCII description for a status code.
///
/// Accepts any `int32_t` (including custom callback status codes); unknown
/// values return `"unknown status"`. Never returns `NULL`. The returned string
/// has static storage duration and MUST NOT be freed.
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_status_string(status: i32) -> *const c_char {
    let bytes: &'static [u8] = match status {
        0 => b"ok\0",
        -1 => b"null pointer\0",
        -2 => b"qubit out of bounds\0",
        -3 => b"circuit error\0",
        -4 => b"parse error\0",
        -5 => b"io error\0",
        -6 => b"compiler error\0",
        -7 => b"simulation error\0",
        -8 => b"invalid parameter\0",
        _ => b"unknown status\0",
    };
    bytes.as_ptr().cast()
}

/// Returns the full library version string (e.g. `"0.1.0-beta.7"`).
///
/// The returned pointer has static storage duration and MUST NOT be freed.
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_version_string() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

/// Returns the runtime C ABI version (matching `CQLIB_ABI_VERSION`).
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_abi_version() -> u32 {
    CQLIB_ABI_VERSION
}

/// Validates a raw pointer + element count and constructs a shared Rust slice
/// without risking multiplication overflow, `isize::MAX` byte-span UB, or
/// unaligned dereference.
///
/// Returns `Ok(&[])` when `len == 0` (even if `ptr` is null).
pub(crate) unsafe fn checked_slice<'a, T>(ptr: *const T, len: usize) -> Result<&'a [T], i32> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(set_last_error(
            CqlibStatus::NullPtr as i32,
            "null pointer passed with non-zero length",
        ));
    }
    if !(ptr as usize).is_multiple_of(std::mem::align_of::<T>()) {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "unaligned input buffer pointer",
        ));
    }
    let Some(bytes) = len.checked_mul(std::mem::size_of::<T>()) else {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input buffer byte size overflow",
        ));
    };
    if bytes > isize::MAX as usize {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input buffer byte size exceeds isize::MAX",
        ));
    }
    if (ptr as usize).checked_add(bytes).is_none() {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input buffer address range wraps around",
        ));
    }
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Validates `a * b` elements and constructs a shared Rust slice.
pub(crate) unsafe fn checked_mul_slice<'a, T>(
    ptr: *const T,
    a: usize,
    b: usize,
) -> Result<&'a [T], i32> {
    let Some(len) = a.checked_mul(b) else {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input slice dimension product overflow",
        ));
    };
    unsafe { checked_slice(ptr, len) }
}

/// Validates `a * b * c` elements and constructs a shared Rust slice.
pub(crate) unsafe fn checked_mul3_slice<'a, T>(
    ptr: *const T,
    a: usize,
    b: usize,
    c: usize,
) -> Result<&'a [T], i32> {
    let Some(ab) = a.checked_mul(b) else {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input slice dimension product overflow",
        ));
    };
    let Some(len) = ab.checked_mul(c) else {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "input slice dimension product overflow",
        ));
    };
    unsafe { checked_slice(ptr, len) }
}

/// Checks whether two half-open byte ranges `[a, a + a_bytes)` and
/// `[b, b + b_bytes)` overlap in memory. Returns `true` conservatively if
/// either range wraps around the address space.
pub(crate) fn byte_ranges_overlap(
    a: *const u8,
    a_bytes: usize,
    b: *const u8,
    b_bytes: usize,
) -> bool {
    if a_bytes == 0 || b_bytes == 0 {
        return false;
    }
    let a_start = a as usize;
    let b_start = b as usize;
    let (Some(a_end), Some(b_end)) = (a_start.checked_add(a_bytes), b_start.checked_add(b_bytes))
    else {
        return true;
    };
    a_start < b_end && b_start < a_end
}

/// Validates an output buffer pointer for `len` elements of `T` without
/// assuming its contents are initialized.
pub(crate) fn validate_out_buffer<T>(ptr: *mut T, len: usize) -> Result<(), i32> {
    if len == 0 {
        return Ok(());
    }
    if ptr.is_null() {
        return Err(set_last_error(
            CqlibStatus::NullPtr as i32,
            "null output buffer passed with non-zero length",
        ));
    }
    if !(ptr as usize).is_multiple_of(std::mem::align_of::<T>()) {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "unaligned output buffer pointer",
        ));
    }
    let Some(bytes) = len.checked_mul(std::mem::size_of::<T>()) else {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "output buffer byte size overflow",
        ));
    };
    if bytes > isize::MAX as usize {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "output buffer byte size exceeds isize::MAX",
        ));
    }
    if (ptr as usize).checked_add(bytes).is_none() {
        return Err(set_last_error(
            CqlibStatus::InvalidParam as i32,
            "output buffer address range wraps around",
        ));
    }
    Ok(())
}

/// Isolates panics at an `i32`-returning FFI boundary, mapping panics to
/// `fallback` (typically `CqlibStatus::InvalidParam as i32` or `CircuitError`)
/// and recording the panic message in thread-local last error.
#[inline]
pub(crate) fn catch_ffi_i32(fallback: i32, f: impl FnOnce() -> i32) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => set_last_error(fallback, panic_payload_message(payload)),
    }
}

/// Isolates panics at a pointer-returning FFI boundary, mapping panics to NULL
/// and recording the panic message with `fallback_code`.
#[inline]
pub(crate) fn catch_ffi_ptr_with<T>(fallback_code: i32, f: impl FnOnce() -> *mut T) -> *mut T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => set_last_error_ptr(fallback_code, panic_payload_message(payload)),
    }
}

/// Isolates panics at a pointer-returning FFI boundary, mapping panics to NULL.
#[inline]
pub(crate) fn catch_ffi_ptr<T>(f: impl FnOnce() -> *mut T) -> *mut T {
    catch_ffi_ptr_with(CqlibStatus::InvalidParam as i32, f)
}

/// Isolates panics at a `usize`-returning FFI boundary, mapping panics to 0.
#[inline]
pub(crate) fn catch_ffi_usize(f: impl FnOnce() -> usize) -> usize {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => {
            set_last_error(
                CqlibStatus::InvalidParam as i32,
                panic_payload_message(payload),
            );
            0
        }
    }
}

/// Isolates panics at an `f64`-returning FFI boundary, mapping panics to NaN.
#[inline]
pub(crate) fn catch_ffi_f64(f: impl FnOnce() -> f64) -> f64 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => {
            set_last_error(
                CqlibStatus::InvalidParam as i32,
                panic_payload_message(payload),
            );
            f64::NAN
        }
    }
}

/// Free a string returned by the C bindings (e.g. `qasm2_dumps`).
#[unsafe(no_mangle)]
pub extern "C" fn cqlib_string_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(ptr));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn test_checked_slice_edge_cases() {
        // Zero length allows NULL.
        let empty = unsafe { checked_slice::<u64>(std::ptr::null(), 0) };
        assert_eq!(empty, Ok(&[][..]));

        // Non-zero length rejects NULL.
        let null_err = unsafe { checked_slice::<u64>(std::ptr::null(), 1) };
        assert_eq!(null_err, Err(CqlibError::NullPtr as i32));

        // Misaligned pointer rejected.
        let misaligned = std::ptr::without_provenance::<u64>(1);
        assert_eq!(
            unsafe { checked_slice(misaligned, 1) },
            Err(CqlibError::InvalidParam as i32)
        );

        // Byte-span overflow and high-address wraparound rejected.
        let aligned = std::ptr::without_provenance::<u64>(8);
        assert_eq!(
            unsafe { checked_slice(aligned, (isize::MAX as usize / 8) + 1) },
            Err(CqlibError::InvalidParam as i32)
        );
        let high = std::ptr::without_provenance::<u64>(usize::MAX - 7);
        assert_eq!(
            unsafe { checked_slice(high, 2) },
            Err(CqlibError::InvalidParam as i32)
        );
        assert_eq!(
            validate_out_buffer(std::ptr::without_provenance_mut::<u64>(usize::MAX - 7), 2),
            Err(CqlibError::InvalidParam as i32)
        );
    }

    #[test]
    fn test_byte_ranges_overlap_cases() {
        let base = std::ptr::without_provenance::<u8>(0x1000);
        // Adjacent non-overlapping ranges.
        assert!(!byte_ranges_overlap(base, 8, base.wrapping_add(8), 8));
        // Partial overlap.
        assert!(byte_ranges_overlap(base, 8, base.wrapping_add(4), 8));
        // Wrapping range is conservatively treated as overlapping.
        let high = std::ptr::without_provenance::<u8>(usize::MAX - 3);
        assert!(byte_ranges_overlap(high, 8, base, 4));
    }

    #[test]
    fn test_catch_ffi_isolates_panics() {
        cqlib_clear_error();
        assert_eq!(catch_ffi_i32(-7, || panic!("boom")), -7);
        assert_eq!(cqlib_last_error_code(), -7);
        let msg = unsafe { CStr::from_ptr(cqlib_last_error_message()) }
            .to_str()
            .unwrap();
        assert!(msg.contains("boom"));

        assert!(catch_ffi_ptr::<u8>(|| panic!("boom ptr")).is_null());
        assert_eq!(catch_ffi_usize(|| panic!("boom usize")), 0);
        assert!(catch_ffi_f64(|| panic!("boom f64")).is_nan());
    }

    #[test]
    fn test_status_tls_and_version_api() {
        assert_eq!(
            std::mem::size_of::<CqlibStatus>(),
            std::mem::size_of::<i32>()
        );
        cqlib_clear_error();
        assert_eq!(cqlib_last_error_code(), CqlibStatus::Ok as i32);
        assert!(cqlib_last_error_message().is_null());

        // Set error with embedded NUL byte; must sanitize cleanly.
        assert_eq!(
            set_last_error(CqlibStatus::ParseError as i32, "bad\0input"),
            -4
        );
        assert_eq!(cqlib_last_error_code(), -4);
        let msg = unsafe { CStr::from_ptr(cqlib_last_error_message()) }
            .to_str()
            .unwrap();
        assert_eq!(msg, "bad input");

        // Thread isolation: another thread starts clean and writes its own error.
        let handle = std::thread::spawn(|| {
            assert_eq!(cqlib_last_error_code(), 0);
            assert!(cqlib_last_error_message().is_null());
            set_last_error(CqlibStatus::CompilerError as i32, "worker error");
            assert_eq!(cqlib_last_error_code(), -6);
        });
        handle.join().unwrap();
        // Main thread error unaffected.
        assert_eq!(cqlib_last_error_code(), -4);

        cqlib_clear_error();
        assert_eq!(cqlib_last_error_code(), 0);
        assert!(cqlib_last_error_message().is_null());

        // Status string known + unknown.
        let ok_str = unsafe { CStr::from_ptr(cqlib_status_string(0)) }
            .to_str()
            .unwrap();
        assert_eq!(ok_str, "ok");
        let unknown_str = unsafe { CStr::from_ptr(cqlib_status_string(-999)) }
            .to_str()
            .unwrap();
        assert_eq!(unknown_str, "unknown status");

        // Version string & ABI version.
        let ver = unsafe { CStr::from_ptr(cqlib_version_string()) }
            .to_str()
            .unwrap();
        assert_eq!(ver, env!("CARGO_PKG_VERSION"));
        assert_eq!(cqlib_abi_version(), CQLIB_ABI_VERSION);
    }
}
