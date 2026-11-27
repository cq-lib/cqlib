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

//! C ABI for the unified `ErrorMitigation` facade.

use crate::circuit::CCircuit;
use crate::error::{CqlibError, byte_ranges_overlap, set_last_error, validate_out_buffer};
use crate::error_mitigation::{
    CErrorMitigation, CEstimatorFn, CEstimatorWithContextFn, CallbackGuard, EstimatorContext,
};
use crate::qis::CHamiltonian;
use cqlib_core::error_mitigation::{
    ErrorMitigation, MitigationMethod, ProcessArgs, RunArgs, VirtualDistillationConfig, ZneConfig,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

/// Mitigation method tags for `error_mitigation_new`.
///
/// | Value | Method              | Extra parameter            |
/// |-------|---------------------|----------------------------|
/// | 0     | ZNE                 | `fold_levels` array        |
/// | 1     | VirtualDistillation | `copies`                   |
pub const MITIGATION_ZNE: u8 = 0;
pub const MITIGATION_VIRTUAL_DISTILLATION: u8 = 1;

/// Extrapolation method tags for `error_mitigation_get_mitigated`.
///
/// | Value | Method              |
/// |-------|---------------------|
/// | 0     | Zne + Polynomial    |
/// | 1     | Zne + Exponential   |
/// | 2     | VirtualDistillation |
pub const PROCESS_ZNE_POLYNOMIAL: u8 = 0;
pub const PROCESS_ZNE_EXPONENTIAL: u8 = 1;
pub const PROCESS_VIRTUAL_DISTILLATION: u8 = 2;

/// Creates a mitigation pipeline over `circuit`.
///
/// - `method == MITIGATION_ZNE`: reads `num_levels` fold levels from
///   `fold_levels` (e.g. `[0, 1, 2]`).
/// - `method == MITIGATION_VIRTUAL_DISTILLATION`: uses `copies`.
///
/// Returns NULL on error or when the parameters do not match the method.
#[unsafe(no_mangle)]
pub extern "C" fn error_mitigation_new(
    circuit: *const CCircuit,
    method: u8,
    fold_levels: *const i32,
    num_levels: usize,
    copies: usize,
) -> *mut CErrorMitigation {
    crate::error::catch_ffi_ptr(|| {
        if circuit.is_null() {
            return std::ptr::null_mut();
        }
        let circuit = unsafe { &(*circuit).inner }.clone();
        let mitigation_method = match method {
            MITIGATION_ZNE => {
                let Some(levels) =
                    crate::error_mitigation::validate_fold_levels(fold_levels, num_levels)
                else {
                    return std::ptr::null_mut();
                };
                MitigationMethod::Zne(ZneConfig {
                    fold_levels: levels,
                })
            }
            MITIGATION_VIRTUAL_DISTILLATION => {
                if copies == 0 {
                    return std::ptr::null_mut();
                }
                MitigationMethod::VirtualDistillation(VirtualDistillationConfig { copies })
            }
            _ => return std::ptr::null_mut(),
        };
        match ErrorMitigation::new(circuit, mitigation_method) {
            Ok(inner) => Box::into_raw(Box::new(CErrorMitigation {
                inner,
                in_callback: AtomicBool::new(false),
            })),
            Err(_) => std::ptr::null_mut(),
        }
    })
}

/// Frees a mitigation pipeline. NULL is allowed.
#[unsafe(no_mangle)]
pub extern "C" fn error_mitigation_free(ptr: *mut CErrorMitigation) {
    if !ptr.is_null() {
        // Refuse to free while a callback is actively borrowing this handle.
        if unsafe { (*std::ptr::addr_of!((*ptr).in_callback)).load(Ordering::Acquire) } {
            set_last_error(
                CqlibError::InvalidParam as i32,
                "error_mitigation_free: cannot free handle while estimator callback is active",
            );
            return;
        }
        unsafe {
            let _ = Box::from_raw(ptr);
        }
    }
}

/// Executes the mitigation sampling stage.
///
/// `method` must match the method configured in `error_mitigation_new`
/// (`MITIGATION_ZNE` or `MITIGATION_VIRTUAL_DISTILLATION`).
///
/// - ZNE method: uses `shots_a` as the shot count (0 = unspecified);
///   `shots_b` is ignored.
/// - VirtualDistillation method: uses `shots_a` for the numerator circuit
///   and `shots_b` for the denominator circuit (both must be > 0).
///
/// `estimator` must not be NULL; it is invoked once per required circuit
/// execution. Returns 0 on success or a negative error code.
#[unsafe(no_mangle)]
pub extern "C" fn error_mitigation_run(
    ptr: *mut CErrorMitigation,
    method: u8,
    hamiltonian: *const CHamiltonian,
    shots_a: usize,
    shots_b: usize,
    estimator: CEstimatorFn,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let Some(estimator_fn) = estimator else {
            return CqlibError::NullPtr as i32;
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return CqlibError::NullPtr as i32;
        }
        let in_cb = unsafe { &*std::ptr::addr_of!((*ptr).in_callback) };
        if in_cb
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return CqlibError::InvalidParam as i32;
        }
        let _guard = CallbackGuard(in_cb);
        let run_args = match method {
            MITIGATION_ZNE => RunArgs::Zne {
                gate_set: None,
                shots: if shots_a > 0 { Some(shots_a) } else { None },
            },
            MITIGATION_VIRTUAL_DISTILLATION => RunArgs::VirtualDistillation {
                shots_numerator: shots_a,
                shots_denominator: shots_b,
            },
            _ => return CqlibError::InvalidParam as i32,
        };
        // Snapshot Hamiltonian so freeing the caller's handle inside the
        // callback cannot cause UAF.
        let hamiltonian_owned = unsafe { (*hamiltonian).inner.clone() };
        // Borrow only the `inner` field (not the whole `CErrorMitigation`) so
        // reentrant reads of `in_callback` do not conflict with `&mut inner`.
        let inner = unsafe { &mut *std::ptr::addr_of_mut!((*ptr).inner) };
        let estimator = crate::error_mitigation::wrap_estimator(estimator_fn);
        match inner.run(&hamiltonian_owned, run_args, &estimator) {
            Ok(()) => 0,
            Err(err) => set_last_error(
                CqlibError::SimulationError as i32,
                format!("error_mitigation_run: {err}"),
            ),
        }
    })
}

/// Context-aware counterpart of [`error_mitigation_run`] accepting a
/// status-returning [`CEstimatorWithContextFn`] and opaque `user_data`.
///
/// If the estimator callback returns a non-zero status code (or returns `0`
/// without writing a finite expectation), remaining circuit executions are
/// short-circuited, the pipeline state is rolled back so the caller may retry,
/// the diagnostic message is recorded in thread-local last error, and the
/// status code is returned directly.
#[unsafe(no_mangle)]
pub extern "C" fn error_mitigation_run_with_context(
    ptr: *mut CErrorMitigation,
    method: u8,
    hamiltonian: *const CHamiltonian,
    shots_a: usize,
    shots_b: usize,
    estimator: CEstimatorWithContextFn,
    user_data: *mut c_void,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        let Some(estimator_fn) = estimator else {
            return set_last_error(
                CqlibError::NullPtr as i32,
                "error_mitigation_run_with_context: estimator is null",
            );
        };
        if ptr.is_null() || hamiltonian.is_null() {
            return set_last_error(
                CqlibError::NullPtr as i32,
                "error_mitigation_run_with_context: ptr or hamiltonian is null",
            );
        }
        let in_cb = unsafe { &*std::ptr::addr_of!((*ptr).in_callback) };
        if in_cb
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return set_last_error(
                CqlibError::InvalidParam as i32,
                "error_mitigation_run_with_context: reentrant or concurrent call on active handle",
            );
        }
        let _guard = CallbackGuard(in_cb);
        let run_args = match method {
            MITIGATION_ZNE => RunArgs::Zne {
                gate_set: None,
                shots: if shots_a > 0 { Some(shots_a) } else { None },
            },
            MITIGATION_VIRTUAL_DISTILLATION => RunArgs::VirtualDistillation {
                shots_numerator: shots_a,
                shots_denominator: shots_b,
            },
            _ => {
                return set_last_error(
                    CqlibError::InvalidParam as i32,
                    format!("error_mitigation_run_with_context: invalid method tag {method}"),
                );
            }
        };
        let hamiltonian_owned = unsafe { (*hamiltonian).inner.clone() };
        let inner = unsafe { &mut *std::ptr::addr_of_mut!((*ptr).inner) };
        let checkpoint = inner.clone();
        let ctx = EstimatorContext::new(estimator_fn, user_data);
        let result = {
            let closure = ctx.estimator();
            inner.run(&hamiltonian_owned, run_args, &closure)
        };
        if let Some((code, msg)) = ctx.take_error() {
            *inner = checkpoint;
            return set_last_error(code, format!("error_mitigation_run_with_context: {msg}"));
        }
        match result {
            Ok(()) => 0,
            Err(err) => {
                *inner = checkpoint;
                set_last_error(
                    CqlibError::SimulationError as i32,
                    format!("error_mitigation_run_with_context: {err}"),
                )
            }
        }
    })
}

/// Produces the final mitigated estimate after `error_mitigation_run`.
///
/// `process_method` is one of the `PROCESS_*` tags. `degree` selects the
/// polynomial degree for ZNE (0 = automatic). Writes the mitigated
/// expectation to `out_expectation` and the variance to `out_variance`
/// (NaN when unavailable). Returns 0 on success or a negative error code.
#[unsafe(no_mangle)]
pub extern "C" fn error_mitigation_get_mitigated(
    ptr: *mut CErrorMitigation,
    process_method: u8,
    degree: usize,
    out_expectation: *mut f64,
    out_variance: *mut f64,
) -> i32 {
    crate::error::catch_ffi_i32(CqlibError::SimulationError as i32, || {
        if ptr.is_null() || out_expectation.is_null() || out_variance.is_null() {
            return set_last_error(
                CqlibError::NullPtr as i32,
                "error_mitigation_get_mitigated: null argument",
            );
        }
        if let Err(code) = validate_out_buffer(out_expectation, 1) {
            return code;
        }
        if let Err(code) = validate_out_buffer(out_variance, 1) {
            return code;
        }
        if byte_ranges_overlap(
            out_expectation.cast::<u8>(),
            std::mem::size_of::<f64>(),
            out_variance.cast::<u8>(),
            std::mem::size_of::<f64>(),
        ) {
            return set_last_error(
                CqlibError::InvalidParam as i32,
                "error_mitigation_get_mitigated: out_expectation and out_variance overlap",
            );
        }
        if unsafe { (*std::ptr::addr_of!((*ptr).in_callback)).load(Ordering::Acquire) } {
            return set_last_error(
                CqlibError::InvalidParam as i32,
                "error_mitigation_get_mitigated: cannot read while estimator callback is active",
            );
        }
        let inner = unsafe { &mut *std::ptr::addr_of_mut!((*ptr).inner) };
        let process_args = match process_method {
            PROCESS_ZNE_POLYNOMIAL => ProcessArgs::Zne {
                method: cqlib_core::error_mitigation::ExtrapolateMethod::Polynomial,
                degree: if degree > 0 { Some(degree) } else { None },
            },
            PROCESS_ZNE_EXPONENTIAL => ProcessArgs::Zne {
                method: cqlib_core::error_mitigation::ExtrapolateMethod::Exponential,
                degree: if degree > 0 { Some(degree) } else { None },
            },
            PROCESS_VIRTUAL_DISTILLATION => ProcessArgs::VirtualDistillation,
            _ => {
                return set_last_error(
                    CqlibError::InvalidParam as i32,
                    format!(
                        "error_mitigation_get_mitigated: invalid process_method {process_method}"
                    ),
                );
            }
        };
        match inner.get_mitigated(process_args) {
            Ok(result) => {
                let variance = result.variance.unwrap_or(f64::NAN);
                unsafe {
                    std::ptr::write(out_expectation, result.expectation);
                    std::ptr::write(out_variance, variance);
                }
                0
            }
            Err(err) => set_last_error(
                CqlibError::SimulationError as i32,
                format!("error_mitigation_get_mitigated: {err}"),
            ),
        }
    })
}
