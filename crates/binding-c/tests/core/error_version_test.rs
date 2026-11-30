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

//! Integration tests for `CqlibStatus`, thread-local `last_error`,
//! version/ABI metadata, and stable by-value C ABI struct layouts.

use binding_c::circuit::{circuit_free, circuit_new};
use binding_c::compile::{
    COMPILE_MODE_NORMAL, CResynthesisConfig, CUnitaryDecomposeConfig, CompileConfigC,
    compile_with_basis,
};
use binding_c::error::{
    CQLIB_ABI_VERSION, CqlibStatus, cqlib_abi_version, cqlib_clear_error, cqlib_last_error_code,
    cqlib_last_error_message, cqlib_status_string, cqlib_version_string,
};
use std::ffi::CStr;
use std::ptr;

#[test]
fn test_error_status_version_and_abi_layouts() {
    assert_eq!(std::mem::size_of::<CqlibStatus>(), 4);
    assert_eq!(std::mem::size_of::<CompileConfigC>(), 8);
    assert_eq!(std::mem::align_of::<CompileConfigC>(), 1);
    assert_eq!(std::mem::size_of::<CUnitaryDecomposeConfig>(), 8);
    assert_eq!(std::mem::align_of::<CUnitaryDecomposeConfig>(), 1);
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(std::mem::size_of::<CResynthesisConfig>(), 56);
        assert_eq!(std::mem::align_of::<CResynthesisConfig>(), 8);
    }

    cqlib_clear_error();
    assert_eq!(cqlib_last_error_code(), CqlibStatus::Ok as i32);
    assert!(cqlib_last_error_message().is_null());

    // Trigger a recorded error via compile_with_basis(empty).
    let c = circuit_new(1);
    let res = compile_with_basis(c, COMPILE_MODE_NORMAL, ptr::null(), 0, ptr::null());
    assert!(res.is_null());
    assert_eq!(cqlib_last_error_code(), CqlibStatus::InvalidParam as i32);
    let msg = unsafe { CStr::from_ptr(cqlib_last_error_message()) }
        .to_str()
        .unwrap();
    assert!(msg.contains("compile_with_basis"));

    // Status string lookup handles both known and custom/unknown codes.
    let status_text =
        unsafe { CStr::from_ptr(cqlib_status_string(CqlibStatus::InvalidParam as i32)) }
            .to_str()
            .unwrap();
    assert_eq!(status_text, "invalid parameter");
    let custom_text = unsafe { CStr::from_ptr(cqlib_status_string(-1001)) }
        .to_str()
        .unwrap();
    assert_eq!(custom_text, "unknown status");

    // Version & ABI checks do not clobber last_error.
    let ver = unsafe { CStr::from_ptr(cqlib_version_string()) }
        .to_str()
        .unwrap();
    assert_eq!(ver, env!("CARGO_PKG_VERSION"));
    assert_eq!(cqlib_abi_version(), CQLIB_ABI_VERSION);
    assert_eq!(cqlib_last_error_code(), CqlibStatus::InvalidParam as i32);

    cqlib_clear_error();
    assert_eq!(cqlib_last_error_code(), 0);
    assert!(cqlib_last_error_message().is_null());
    circuit_free(c);
}
