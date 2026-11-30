// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2025-2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
//
// Any modifications or derivative works of this code must retain this
// copyright notice, and modified files need to carry a notice indicating
// that they have been altered from the originals.

// pyo3 0.29's `#[pyclass(from_py_object)]` codegen emits
// `Clone::clone(&*obj.extract::<PyClassGuard<_>>())`, and newer clippy
// builds (1.98+) lint macro-expansion code, tripping `clippy::clone_on_copy`
// on the crate's Copy wrapper types. The call lives in upstream macro
// output and cannot be edited here, so allow it until pyo3 0.30 fixes the
// span. (Older clippy, e.g. the 1.97.1 used by CI, does not lint macro
// output, making this allow a no-op there.)
#![allow(clippy::clone_on_copy)]

pub mod circuit;
pub mod compile;
pub mod device;
pub mod error_mitigation;
pub mod ir;
pub mod qis;
mod utils;
pub mod visualization;

use pyo3::prelude::*;

/// A Python module implemented in Rust.
#[pymodule]
#[pyo3(name = "_native")]
fn binding_python(m: &Bound<'_, PyModule>) -> PyResult<()> {
    circuit::register_circuit_module(m)?;
    compile::register_compile_module(m)?;
    device::register_device_module(m)?;
    error_mitigation::register_error_mitigation_module(m)?;
    ir::register_ir_module(m)?;
    qis::register_qis_module(m)?;
    visualization::register_visualization_module(m)?;

    Ok(())
}
