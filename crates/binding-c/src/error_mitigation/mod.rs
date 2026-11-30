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

//! C ABI for the error mitigation module.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod unified;
pub mod virtual_distillation;
pub mod zne;

use crate::circuit::CCircuit;
use crate::error::{CqlibError, CqlibStatus};
use crate::qis::CHamiltonian;
use cqlib_core::circuit::Circuit;
use cqlib_core::error_mitigation::{ErrorMitigation, ErrorMitigationError};
use cqlib_core::qis::Hamiltonian;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// RAII guard for exclusive mutable-handle callback protection (`CErrorMitigation`).
pub(crate) struct CallbackGuard<'a>(pub &'a AtomicBool);

impl Drop for CallbackGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// RAII guard tracking concurrent active callbacks on immutable (`const`) handles
/// (`CZneMitigation`, `CVirtualDistillation`) without data races.
pub(crate) struct ActiveCallbackGuard<'a>(pub &'a AtomicUsize);

impl<'a> ActiveCallbackGuard<'a> {
    pub(crate) fn enter(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter)
    }
}

impl Drop for ActiveCallbackGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Opaque handle around [`ErrorMitigation`] for C ABI.
pub struct CErrorMitigation {
    pub inner: ErrorMitigation,
    pub(crate) in_callback: AtomicBool,
}

/// Validates ZNE fold levels: non-empty, non-negative, and bounded so that
/// `2 * level + 1` cannot overflow `i32`.
pub(crate) fn validate_fold_levels(fold_levels: *const i32, num_levels: usize) -> Option<Vec<i32>> {
    if num_levels == 0 || fold_levels.is_null() {
        return None;
    }
    let slice = unsafe { crate::error::checked_slice(fold_levels, num_levels) }.ok()?;
    let max_level = (i32::MAX - 1) / 2;
    if slice.iter().any(|&level| level < 0 || level > max_level) {
        return None;
    }
    Some(slice.to_vec())
}

/// Opaque handle around [`cqlib_core::error_mitigation::ZNEMitigation`] for C ABI
/// (defined in `zne`).
pub use zne::CZneMitigation;

/// Opaque handle around [`cqlib_core::error_mitigation::VirtualDistillation`] for
/// C ABI.
pub struct CVirtualDistillation {
    pub inner: cqlib_core::error_mitigation::VirtualDistillation,
    pub(crate) base_width: usize,
    pub(crate) active_callbacks: AtomicUsize,
}

/// Owned list of folded circuits returned by `zne_mitigation_fold_circuit`.
pub struct CCircuitList {
    pub items: Vec<Circuit>,
}

/// Nullable C estimator callback invoked by `error_mitigation_run`,
/// `zne_run_em_sequence*`, and `virtual_distillation_run_*`.
///
/// Passing `NULL` is rejected with `CqlibError::NullPtr` (`-1`).
/// The callback receives the folded circuit, the observable, and the shot
/// count (0 means "not specified"). It must write the estimated expectation
/// value (and optionally its variance, NaN if unknown) through the out
/// pointers. All pointers are valid only for the duration of the call;
/// the Hamiltonian handle must not be freed by the callback, and the callback
/// must not re-enter or free the owning mitigation handle.
pub type CEstimatorFn = Option<
    extern "C" fn(
        circuit: *const CCircuit,
        hamiltonian: *const CHamiltonian,
        shots: usize,
        expectation: *mut f64,
        variance: *mut f64,
    ),
>;

/// Wraps a C callback into the Rust `Estimator` closure.
///
/// The C side receives borrowed handles that are only valid during the
/// callback; the Hamiltonian pointer may be null.
pub(crate) fn wrap_estimator(
    callback: extern "C" fn(
        circuit: *const CCircuit,
        hamiltonian: *const CHamiltonian,
        shots: usize,
        expectation: *mut f64,
        variance: *mut f64,
    ),
) -> impl Fn(&Circuit, Option<&Hamiltonian>, Option<usize>) -> (f64, f64) {
    move |circuit: &Circuit, hamiltonian: Option<&Hamiltonian>, shots: Option<usize>| {
        let circuit_wrapper = CCircuit {
            inner: circuit.clone(),
        };
        let hamiltonian_wrapper = hamiltonian.map(|h| CHamiltonian { inner: h.clone() });
        let mut expectation = f64::NAN;
        let mut variance = f64::NAN;
        callback(
            &circuit_wrapper,
            hamiltonian_wrapper
                .as_ref()
                .map(|w| w as *const CHamiltonian)
                .unwrap_or(std::ptr::null()),
            shots.unwrap_or(0),
            &mut expectation,
            &mut variance,
        );
        (expectation, variance)
    }
}

/// Nullable C estimator callback with caller context (`user_data`) and an
/// `int32_t` status return (`0` on success, non-zero to abort and propagate).
///
/// Passing `NULL` is rejected with `CQLIB_STATUS_NULL_PTR` (`-1`).
/// All pointer arguments (`circuit`, `hamiltonian`, `expectation`, `variance`)
/// are borrowed temporaries valid ONLY for the duration of this callback
/// invocation and MUST NOT be retained or freed by the callback.
///
/// When the callback returns `0`, it must write a finite expectation value to
/// `*expectation` (and optionally a finite variance to `*variance`, leaving
/// NaN when unknown; infinite variance is rejected). Returning any non-zero
/// status short-circuits subsequent callback invocations and propagates that
/// status code to the caller.
pub type CEstimatorWithContextFn = Option<
    extern "C" fn(
        circuit: *const CCircuit,
        hamiltonian: *const CHamiltonian,
        shots: usize,
        expectation: *mut f64,
        variance: *mut f64,
        user_data: *mut c_void,
    ) -> i32,
>;

/// Adapter bridging [`CEstimatorWithContextFn`] to `cqlib_core`'s `Estimator`
/// closure while recording the first callback failure and short-circuiting
/// subsequent invocations.
pub(crate) struct EstimatorContext {
    callback: extern "C" fn(
        circuit: *const CCircuit,
        hamiltonian: *const CHamiltonian,
        shots: usize,
        expectation: *mut f64,
        variance: *mut f64,
        user_data: *mut c_void,
    ) -> i32,
    user_data: *mut c_void,
    status: Cell<i32>,
    error_message: RefCell<Option<String>>,
}

impl EstimatorContext {
    pub(crate) fn new(
        callback: extern "C" fn(
            circuit: *const CCircuit,
            hamiltonian: *const CHamiltonian,
            shots: usize,
            expectation: *mut f64,
            variance: *mut f64,
            user_data: *mut c_void,
        ) -> i32,
        user_data: *mut c_void,
    ) -> Self {
        Self {
            callback,
            user_data,
            status: Cell::new(0),
            error_message: RefCell::new(None),
        }
    }

    pub(crate) fn estimator(
        &self,
    ) -> impl Fn(&Circuit, Option<&Hamiltonian>, Option<usize>) -> (f64, f64) + '_ {
        move |circuit: &Circuit, hamiltonian: Option<&Hamiltonian>, shots: Option<usize>| {
            if self.status.get() != 0 {
                return (f64::NAN, f64::NAN);
            }
            let circuit_wrapper = CCircuit {
                inner: circuit.clone(),
            };
            let hamiltonian_wrapper = hamiltonian.map(|h| CHamiltonian { inner: h.clone() });
            let mut expectation = f64::NAN;
            let mut variance = f64::NAN;
            let rc = (self.callback)(
                &circuit_wrapper,
                hamiltonian_wrapper
                    .as_ref()
                    .map(|w| w as *const CHamiltonian)
                    .unwrap_or(std::ptr::null()),
                shots.unwrap_or(0),
                &mut expectation,
                &mut variance,
                self.user_data,
            );
            if rc != 0 {
                self.status.set(rc);
                *self.error_message.borrow_mut() =
                    Some(format!("estimator callback failed with status {rc}"));
                return (f64::NAN, f64::NAN);
            }
            if !expectation.is_finite() {
                self.status.set(CqlibStatus::SimulationError as i32);
                *self.error_message.borrow_mut() = Some(
                    "estimator callback returned 0 without writing a finite expectation"
                        .to_string(),
                );
                return (f64::NAN, f64::NAN);
            }
            if variance.is_infinite() {
                self.status.set(CqlibStatus::SimulationError as i32);
                *self.error_message.borrow_mut() =
                    Some("estimator callback wrote non-finite infinite variance".to_string());
                return (f64::NAN, f64::NAN);
            }
            (expectation, variance)
        }
    }

    pub(crate) fn take_error(&self) -> Option<(i32, String)> {
        let code = self.status.get();
        if code == 0 {
            None
        } else {
            let msg = self
                .error_message
                .borrow_mut()
                .take()
                .unwrap_or_else(|| format!("estimator callback failed with status {code}"));
            Some((code, msg))
        }
    }
}

/// Maps an `ErrorMitigationError` to a C error code.
///
/// Invalid parameter shapes (copies, fold level, polynomial degree, result
/// length, sign) map to `InvalidParam` (-8); circuit-level failures map to
/// `CircuitError` (-3); everything else follows the unified-facade precedent
/// and maps to `SimulationError` (-7).
pub(crate) fn em_error_code(error: &ErrorMitigationError) -> i32 {
    match error {
        ErrorMitigationError::Circuit(_) => CqlibError::CircuitError as i32,
        ErrorMitigationError::InvalidCopies(_)
        | ErrorMitigationError::InvalidFoldLevel(_)
        | ErrorMitigationError::InvalidPolynomialDegree { .. }
        | ErrorMitigationError::HamiltonianQubitCountMismatch { .. }
        | ErrorMitigationError::EmptyNoisyResults
        | ErrorMitigationError::NoisyResultsLengthMismatch { .. }
        | ErrorMitigationError::NonPositiveNoisyResults => CqlibError::InvalidParam as i32,
        _ => CqlibError::SimulationError as i32,
    }
}

pub use unified::*;
pub use virtual_distillation::*;
pub use zne::*;
