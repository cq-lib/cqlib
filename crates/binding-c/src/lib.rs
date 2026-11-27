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

//! C binding for Cqlib quantum computing library.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod circuit;
pub mod compile;
pub mod device;
pub mod error;
pub mod error_mitigation;
pub mod ir;
pub mod qis;
pub mod visualization;

pub use error::{
    CQLIB_ABI_VERSION, CqlibStatus, cqlib_abi_version, cqlib_clear_error, cqlib_last_error_code,
    cqlib_last_error_message, cqlib_status_string, cqlib_string_free, cqlib_version_string,
};

// Compile-time ABI layout verification for `num_complex::Complex64` against
// the `typedef struct Complex64 { double re; double im; } Complex64;` emitted
// by `build.rs`.
const _: () = {
    assert!(std::mem::size_of::<num_complex::Complex64>() == 2 * std::mem::size_of::<f64>());
    assert!(std::mem::align_of::<num_complex::Complex64>() == std::mem::align_of::<f64>());
    assert!(std::mem::offset_of!(num_complex::Complex64, re) == 0);
    assert!(std::mem::offset_of!(num_complex::Complex64, im) == std::mem::size_of::<f64>());
};
