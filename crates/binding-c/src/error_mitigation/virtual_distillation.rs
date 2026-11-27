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

//! C ABI for `VirtualDistillation`.

use crate::circuit::CCircuit;
use crate::error::{CqlibError, byte_ranges_overlap, set_last_error, validate_out_buffer};
use crate::error_mitigation::{
    ActiveCallbackGuard, CEstimatorFn, CEstimatorWithContextFn, CVirtualDistillation,
    EstimatorContext, em_error_code,
};
use crate::qis::CHamiltonian;
use cqlib_core::error_mitigation::VirtualDistillation;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Validates that `copies >= 2` and the resulting copy-swap circuit width
/// `copies * base_width + 1` fits in both `usize` and `u32` (required for
/// ancilla `Qubit::new(total_qubits as u32)`).
fn valid_vd_copies(base_width: usize, copies: usize) -> bool {
    if copies < 2 {
        return false;
    }
    copies
        .checked_mul(base_width)
        .and_then(|v| v.checked_add(1))
        .and_then(|v| u32::try_from(v).ok())
        .is_some()
}

/// Creates a virtual distillation helper over `circuit` with `copies`
/// replicated registers. Returns NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_new(
    circuit: *const CCircuit,
    copies: usize,
) -> *mut CVirtualDistillation {
    crate::error::catch_ffi_ptr(|| {
        if circuit.is_null() {
            return std::ptr::null_mut();
        }
        let circuit = unsafe { &(*circuit).inner }.clone();
        let base_width = circuit.num_qubits();
        if !valid_vd_copies(base_width, copies) {
            return std::ptr::null_mut();
        }
        match VirtualDistillation::new(circuit, copies) {
            Ok(inner) => Box::into_raw(Box::new(CVirtualDistillation {
                inner,
                base_width,
                active_callbacks: AtomicUsize::new(0),
            })),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// Frees a virtual distillation helper. NULL is allowed.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_free(ptr: *mut CVirtualDistillation) {
    if !ptr.is_null() {
        if unsafe { (*std::ptr::addr_of!((*ptr).active_callbacks)).load(Ordering::Acquire) } > 0 {
            set_last_error(
                CqlibError::InvalidParam as i32,
                "virtual_distillation_free: cannot free handle while estimator callback is active",
            );
            return;
        }
        unsafe {
            let _ = Box::from_raw(ptr);
        }
    }
}

/// Builds the copy-swap circuit used by the virtual distillation protocol
/// (a Hadamard-test circuit: one preparation per configured copy, a Hadamard
/// on a trailing ancilla qubit, and a ladder of ancilla-controlled SWAPs
/// between adjacent copies).
///
/// The circuit width is `copies * base_width + 1`, where the last qubit is
/// the ancilla. Returns an owned `CCircuit*` (free with `circuit_free`), or
/// NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_build_circuit(
    ptr: *const CVirtualDistillation,
) -> *mut CCircuit {
    crate::error::catch_ffi_ptr(|| {
        if ptr.is_null() {
            return std::ptr::null_mut();
        }
        let vd = unsafe { &(*ptr).inner };
        match vd.build_copy_swap_circuit() {
            Ok(circuit) => Box::into_raw(Box::new(CCircuit { inner: circuit })),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// Builds the copy-swap circuit from the base circuit (the C mirror of
/// `VirtualDistillation::build_copy_swap_circuit`).
///
/// The circuit contains one preparation per configured copy, a Hadamard
/// gate on a trailing ancilla qubit, and a ladder of ancilla-controlled
/// SWAPs (McGates) between adjacent copies. The width is
/// `copies * base_width + 1`. Returns an owned `CCircuit*` (free with
/// `circuit_free`), or NULL on NULL input or a build failure.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_build_copy_swap_circuit(
    ptr: *const CVirtualDistillation,
) -> *mut CCircuit {
    virtual_distillation_build_circuit(ptr)
}

// ===== Fine-grained VirtualDistillation API (checklist section 5) =====

/// Returns the configured number of copies, or 0 for NULL.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_copies(ptr: *const CVirtualDistillation) -> usize {
    if ptr.is_null() {
        return 0;
    }
    unsafe { (*ptr).inner.copies() }
}

/// Updates the configured number of copies (at least 2 required).
///
/// Returns 0 on success, -1 for NULL, or -8 for invalid copies.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_set_copies(
    ptr: *mut CVirtualDistillation,
    copies: usize,
) -> i32 {
    if ptr.is_null() {
        return CqlibError::NullPtr as i32;
    }
    if unsafe { (*std::ptr::addr_of!((*ptr).active_callbacks)).load(Ordering::Acquire) } > 0 {
        return set_last_error(
            CqlibError::InvalidParam as i32,
            "virtual_distillation_set_copies: cannot mutate handle while estimator callback is active",
        );
    }
    let vd = unsafe { &mut *ptr };
    if !valid_vd_copies(vd.base_width, copies) {
        return CqlibError::InvalidParam as i32;
    }
    match vd.inner.set_copies(copies) {
        Ok(()) => CqlibError::Ok as i32,
        Err(err) => em_error_code(&err),
    }
}

/// Runs the numerator circuit through `estimator` and writes the estimated
/// mean and variance to the out pointers.
///
/// The estimator receives the copy-swap circuit, a Hamiltonian expanded to
/// the full copy-swap width (the original Pauli terms on the first copy's
/// qubits, identity elsewhere, and an X on the ancilla qubit), and `shots`.
/// Returns 0 on success or a negative error code.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_numerator_circuit(
    ptr: *const CVirtualDistillation,
    hamiltonian: *const CHamiltonian,
    shots: usize,
    estimator: CEstimatorFn,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let Some(estimator_fn) = estimator else {
            return CqlibError::NullPtr as i32;
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return CqlibError::NullPtr as i32;
        }
        if let Err(code) = validate_vd_outputs(
            "virtual_distillation_run_numerator_circuit",
            out_mean,
            out_variance,
        ) {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let hamiltonian = unsafe { (*hamiltonian).inner.clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let estimator = crate::error_mitigation::wrap_estimator(estimator_fn);
        match vd.run_numerator_circuit(&hamiltonian, shots, &estimator) {
            Ok((mean, variance)) => {
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => em_error_code(&err),
        }
    })
}

/// Runs the denominator circuit through `estimator` and writes the estimated
/// mean and variance to the out pointers.
///
/// The estimator receives the copy-swap circuit, the denominator Hamiltonian
/// (a single X term on the ancilla qubit, identity elsewhere), and `shots`.
/// Returns 0 on success or a negative error code.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_denominator_circuit(
    ptr: *const CVirtualDistillation,
    shots: usize,
    estimator: CEstimatorFn,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let Some(estimator_fn) = estimator else {
            return CqlibError::NullPtr as i32;
        };
        if ptr.is_null() {
            return CqlibError::NullPtr as i32;
        }
        if let Err(code) = validate_vd_outputs(
            "virtual_distillation_run_denominator_circuit",
            out_mean,
            out_variance,
        ) {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let estimator = crate::error_mitigation::wrap_estimator(estimator_fn);
        match vd.run_denominator_circuit(shots, &estimator) {
            Ok((mean, variance)) => {
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => em_error_code(&err),
        }
    })
}

/// Runs the full virtual distillation protocol and writes the mitigated mean
/// and variance to the out pointers (`mu_vd = mu_numerator / mu_denominator`).
///
/// `shots_numerator` and `shots_denominator` are forwarded to the estimator;
/// sampling randomness is owned by the estimator (the core API takes no
/// seed). Returns 0 on success or a negative error code (-8 when the
/// Hamiltonian width does not match the circuit, -7 when the denominator
/// mean is zero).
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_vd(
    ptr: *const CVirtualDistillation,
    hamiltonian: *const CHamiltonian,
    shots_numerator: usize,
    shots_denominator: usize,
    estimator: CEstimatorFn,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let Some(estimator_fn) = estimator else {
            return CqlibError::NullPtr as i32;
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return CqlibError::NullPtr as i32;
        }
        if let Err(code) =
            validate_vd_outputs("virtual_distillation_run_vd", out_mean, out_variance)
        {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let hamiltonian = unsafe { (*hamiltonian).inner.clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let estimator = crate::error_mitigation::wrap_estimator(estimator_fn);
        match vd.run_vd(&hamiltonian, shots_numerator, shots_denominator, &estimator) {
            Ok((mean, variance)) => {
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => em_error_code(&err),
        }
    })
}

fn validate_vd_outputs(api: &str, out_mean: *mut f64, out_variance: *mut f64) -> Result<(), i32> {
    if out_mean.is_null() || out_variance.is_null() {
        return Err(set_last_error(
            CqlibError::NullPtr as i32,
            format!("{api}: out_mean or out_variance is null"),
        ));
    }
    validate_out_buffer(out_mean, 1)?;
    validate_out_buffer(out_variance, 1)?;
    if byte_ranges_overlap(
        out_mean.cast::<u8>(),
        std::mem::size_of::<f64>(),
        out_variance.cast::<u8>(),
        std::mem::size_of::<f64>(),
    ) {
        return Err(set_last_error(
            CqlibError::InvalidParam as i32,
            format!("{api}: out_mean and out_variance buffers overlap"),
        ));
    }
    Ok(())
}

/// Context-aware counterpart of [`virtual_distillation_run_numerator_circuit`].
///
/// On callback failure, `out_mean` and `out_variance` are left untouched and
/// the callback's non-zero status code is returned.
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_numerator_circuit_with_context(
    ptr: *const CVirtualDistillation,
    hamiltonian: *const CHamiltonian,
    shots: usize,
    estimator: CEstimatorWithContextFn,
    user_data: *mut c_void,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let api = "virtual_distillation_run_numerator_circuit_with_context";
        let Some(estimator_fn) = estimator else {
            return set_last_error(
                CqlibError::NullPtr as i32,
                format!("{api}: estimator is null"),
            );
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return set_last_error(
                CqlibError::NullPtr as i32,
                format!("{api}: ptr or hamiltonian is null"),
            );
        }
        if let Err(code) = validate_vd_outputs(api, out_mean, out_variance) {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let hamiltonian = unsafe { (*hamiltonian).inner.clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let ctx = EstimatorContext::new(estimator_fn, user_data);
        let result = {
            let closure = ctx.estimator();
            vd.run_numerator_circuit(&hamiltonian, shots, &closure)
        };
        if let Some((code, msg)) = ctx.take_error() {
            return set_last_error(code, format!("{api}: {msg}"));
        }
        match result {
            Ok((mean, variance)) => {
                if !mean.is_finite() || variance.is_infinite() {
                    return set_last_error(
                        CqlibError::SimulationError as i32,
                        format!("{api}: computed non-finite result"),
                    );
                }
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => set_last_error(em_error_code(&err), format!("{api}: {err}")),
        }
    })
}

/// Context-aware counterpart of [`virtual_distillation_run_denominator_circuit`].
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_denominator_circuit_with_context(
    ptr: *const CVirtualDistillation,
    shots: usize,
    estimator: CEstimatorWithContextFn,
    user_data: *mut c_void,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let api = "virtual_distillation_run_denominator_circuit_with_context";
        let Some(estimator_fn) = estimator else {
            return set_last_error(
                CqlibError::NullPtr as i32,
                format!("{api}: estimator is null"),
            );
        };
        if ptr.is_null() {
            return set_last_error(CqlibError::NullPtr as i32, format!("{api}: ptr is null"));
        }
        if let Err(code) = validate_vd_outputs(api, out_mean, out_variance) {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let ctx = EstimatorContext::new(estimator_fn, user_data);
        let result = {
            let closure = ctx.estimator();
            vd.run_denominator_circuit(shots, &closure)
        };
        if let Some((code, msg)) = ctx.take_error() {
            return set_last_error(code, format!("{api}: {msg}"));
        }
        match result {
            Ok((mean, variance)) => {
                if !mean.is_finite() || variance.is_infinite() {
                    return set_last_error(
                        CqlibError::SimulationError as i32,
                        format!("{api}: computed non-finite result"),
                    );
                }
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => set_last_error(em_error_code(&err), format!("{api}: {err}")),
        }
    })
}

/// Context-aware counterpart of [`virtual_distillation_run_vd`].
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "C" fn virtual_distillation_run_vd_with_context(
    ptr: *const CVirtualDistillation,
    hamiltonian: *const CHamiltonian,
    shots_numerator: usize,
    shots_denominator: usize,
    estimator: CEstimatorWithContextFn,
    user_data: *mut c_void,
    out_mean: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let api = "virtual_distillation_run_vd_with_context";
        let Some(estimator_fn) = estimator else {
            return set_last_error(
                CqlibError::NullPtr as i32,
                format!("{api}: estimator is null"),
            );
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return set_last_error(
                CqlibError::NullPtr as i32,
                format!("{api}: ptr or hamiltonian is null"),
            );
        }
        if let Err(code) = validate_vd_outputs(api, out_mean, out_variance) {
            return code;
        }
        let vd = unsafe { (*std::ptr::addr_of!((*ptr).inner)).clone() };
        let hamiltonian = unsafe { (*hamiltonian).inner.clone() };
        let _guard =
            ActiveCallbackGuard::enter(unsafe { &*std::ptr::addr_of!((*ptr).active_callbacks) });
        let ctx = EstimatorContext::new(estimator_fn, user_data);
        let result = {
            let closure = ctx.estimator();
            vd.run_vd(&hamiltonian, shots_numerator, shots_denominator, &closure)
        };
        if let Some((code, msg)) = ctx.take_error() {
            return set_last_error(code, format!("{api}: {msg}"));
        }
        match result {
            Ok((mean, variance)) => {
                if !mean.is_finite() || variance.is_infinite() {
                    return set_last_error(
                        CqlibError::SimulationError as i32,
                        format!("{api}: computed non-finite result"),
                    );
                }
                unsafe {
                    std::ptr::write(out_mean, mean);
                    std::ptr::write(out_variance, variance);
                }
                CqlibError::Ok as i32
            }
            Err(err) => set_last_error(em_error_code(&err), format!("{api}: {err}")),
        }
    })
}
