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

//! Error codes and shared utilities for C bindings.

#![allow(dead_code)]

use std::ffi::CString;
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Error codes returned by C binding functions.
#[repr(i32)]
pub enum CqlibError {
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
        return Err(CqlibError::NullPtr as i32);
    }
    if !(ptr as usize).is_multiple_of(std::mem::align_of::<T>()) {
        return Err(CqlibError::InvalidParam as i32);
    }
    let Some(bytes) = len.checked_mul(std::mem::size_of::<T>()) else {
        return Err(CqlibError::InvalidParam as i32);
    };
    if bytes > isize::MAX as usize {
        return Err(CqlibError::InvalidParam as i32);
    }
    if (ptr as usize).checked_add(bytes).is_none() {
        return Err(CqlibError::InvalidParam as i32);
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
        return Err(CqlibError::InvalidParam as i32);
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
        return Err(CqlibError::InvalidParam as i32);
    };
    let Some(len) = ab.checked_mul(c) else {
        return Err(CqlibError::InvalidParam as i32);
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
        return Err(CqlibError::NullPtr as i32);
    }
    if !(ptr as usize).is_multiple_of(std::mem::align_of::<T>()) {
        return Err(CqlibError::InvalidParam as i32);
    }
    let Some(bytes) = len.checked_mul(std::mem::size_of::<T>()) else {
        return Err(CqlibError::InvalidParam as i32);
    };
    if bytes > isize::MAX as usize {
        return Err(CqlibError::InvalidParam as i32);
    }
    if (ptr as usize).checked_add(bytes).is_none() {
        return Err(CqlibError::InvalidParam as i32);
    }
    Ok(())
}

/// Isolates panics at an `i32`-returning FFI boundary, mapping panics to
/// `fallback` (typically `CqlibError::InvalidParam as i32` or `CircuitError`).
#[inline]
pub(crate) fn catch_ffi_i32(fallback: i32, f: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// Isolates panics at a pointer-returning FFI boundary, mapping panics to NULL.
#[inline]
pub(crate) fn catch_ffi_ptr<T>(f: impl FnOnce() -> *mut T) -> *mut T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(std::ptr::null_mut())
}

/// Isolates panics at a `usize`-returning FFI boundary, mapping panics to 0.
#[inline]
pub(crate) fn catch_ffi_usize(f: impl FnOnce() -> usize) -> usize {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(0)
}

/// Isolates panics at an `f64`-returning FFI boundary, mapping panics to NaN.
#[inline]
pub(crate) fn catch_ffi_f64(f: impl FnOnce() -> f64) -> f64 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(f64::NAN)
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
        assert_eq!(catch_ffi_i32(-7, || panic!("boom")), -7);
        assert!(catch_ffi_ptr::<u8>(|| panic!("boom")).is_null());
        assert_eq!(catch_ffi_usize(|| panic!("boom")), 0);
        assert!(catch_ffi_f64(|| panic!("boom")).is_nan());
    }
}
