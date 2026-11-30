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

//! C ABI entry point for the compiler pipeline.

use crate::circuit::CCircuit;
use crate::compile::resource::{CResourcePolicy, resource_policy_or_default};
use crate::compile::transform::standard_instructions_from_names;
use crate::compile::{
    CCompileResult, COMPILE_MODE_ENHANCED, COMPILE_MODE_NORMAL, COMPILE_TARGET_LOGICAL,
    CompileConfigC,
};
use crate::device::{CDevice, CLayout};
use crate::error::{CqlibError, CqlibStatus, catch_ffi_ptr_with, set_last_error_ptr};
use cqlib_core::compile::{
    CompileConfig, CompileMode, CompileTarget, DeviceCompileTarget, compile as cqlib_compile,
};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

pub(crate) fn parse_compile_mode(mode: u8, api: &str) -> Result<CompileMode, ()> {
    match mode {
        COMPILE_MODE_NORMAL => Ok(CompileMode::Normal),
        COMPILE_MODE_ENHANCED => Ok(CompileMode::Enhanced),
        _ => {
            crate::error::set_last_error(
                CqlibStatus::InvalidParam as i32,
                format!("{api}: invalid compile mode tag {mode}"),
            );
            Err(())
        }
    }
}

pub(crate) fn parse_compile_seed(seed: i64, api: &str) -> Result<Option<u32>, ()> {
    if seed < 0 {
        return Ok(None);
    }
    match u32::try_from(seed) {
        Ok(value) => Ok(Some(value)),
        Err(_) => {
            crate::error::set_last_error(
                CqlibStatus::InvalidParam as i32,
                format!("{api}: seed {seed} exceeds u32::MAX"),
            );
            Err(())
        }
    }
}

pub(crate) fn parse_non_empty_basis(
    gate_names: *const *const c_char,
    len: usize,
    api: &str,
) -> Result<Vec<cqlib_core::circuit::Instruction>, ()> {
    if len == 0 {
        crate::error::set_last_error(
            CqlibStatus::InvalidParam as i32,
            format!("{api}: target basis gate list must not be empty"),
        );
        return Err(());
    }
    standard_instructions_from_names(gate_names, len).map_err(|_| ())
}

fn compile_with_policy_impl(
    api: &str,
    circuit: *const CCircuit,
    config: CompileConfigC,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    catch_ffi_ptr_with(CqlibStatus::CompilerError as i32, || {
        if circuit.is_null() {
            return set_last_error_ptr(
                CqlibStatus::NullPtr as i32,
                format!("{api}: circuit is null"),
            );
        }
        let Ok(mode) = parse_compile_mode(config.mode, api) else {
            return std::ptr::null_mut();
        };
        let target = match config.target {
            COMPILE_TARGET_LOGICAL => CompileTarget::Logical,
            other => {
                return set_last_error_ptr(
                    CqlibStatus::InvalidParam as i32,
                    format!(
                        "{api}: unsupported compile target {other}; only COMPILE_TARGET_LOGICAL is accepted"
                    ),
                );
            }
        };
        let cfg = CompileConfig {
            mode,
            target,
            resource_policy: resource_policy_or_default(policy),
        };
        let circuit = unsafe { &(*circuit).inner };
        match cqlib_compile(circuit, cfg) {
            Ok(result) => Box::into_raw(Box::new(CCompileResult { inner: result })),
            Err(err) => {
                set_last_error_ptr(CqlibStatus::CompilerError as i32, format!("{api}: {err}"))
            }
        }
    })
}

/// Run the configured compiler workflow over `circuit`.
///
/// `config.mode` selects `Normal` or `Enhanced`. `config.target` must be
/// `COMPILE_TARGET_LOGICAL`; unsupported targets (or unknown tags) are
/// rejected with NULL rather than silently falling back to logical
/// compilation (use `compile_with_basis`, `compile_with_device*`, or
/// `compile_with_topology_basis` for other targets).
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile(circuit: *const CCircuit, config: CompileConfigC) -> *mut CCompileResult {
    compile_with_policy_impl("compile", circuit, config, std::ptr::null())
}

/// Logical-target counterpart of [`compile`] accepting an optional
/// `CResourcePolicy*` (`NULL` selects `ResourcePolicy::default()`).
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile_with_policy(
    circuit: *const CCircuit,
    config: CompileConfigC,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    compile_with_policy_impl("compile_with_policy", circuit, config, policy)
}

/// Run the configured compiler workflow lowering `circuit` to an explicit
/// standard-gate basis (`CompileTarget::Basis`).
///
/// - `mode` is one of `COMPILE_MODE_*`.
/// - `gate_names` points to `len` non-empty standard-gate names (e.g. `"H"`, `"CZ"`).
/// - `policy` may be NULL to select `ResourcePolicy::default()`.
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile_with_basis(
    circuit: *const CCircuit,
    mode: u8,
    gate_names: *const *const c_char,
    len: usize,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    catch_ffi_ptr_with(CqlibStatus::CompilerError as i32, || {
        let api = "compile_with_basis";
        if circuit.is_null() {
            return set_last_error_ptr(
                CqlibStatus::NullPtr as i32,
                format!("{api}: circuit is null"),
            );
        }
        let Ok(mode) = parse_compile_mode(mode, api) else {
            return std::ptr::null_mut();
        };
        let Ok(basis) = parse_non_empty_basis(gate_names, len, api) else {
            return std::ptr::null_mut();
        };
        let cfg = CompileConfig {
            mode,
            target: CompileTarget::Basis(basis),
            resource_policy: resource_policy_or_default(policy),
        };
        let circuit = unsafe { &(*circuit).inner };
        match cqlib_compile(circuit, cfg) {
            Ok(result) => Box::into_raw(Box::new(CCompileResult { inner: result })),
            Err(err) => {
                set_last_error_ptr(CqlibStatus::CompilerError as i32, format!("{api}: {err}"))
            }
        }
    })
}

/// Free a compile result. NULL is allowed.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_free(ptr: *mut CCompileResult) {
    if !ptr.is_null() {
        unsafe {
            let _ = Box::from_raw(ptr);
        }
    }
}

/// Wrap a `Circuit*` around the optimized circuit stored in `result`.
///
/// The returned circuit is a deep clone of the result's circuit, so the
/// caller can free `result` independently. Returns NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_circuit(ptr: *const CCompileResult) -> *mut CCircuit {
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { &*ptr };
    Box::into_raw(Box::new(CCircuit {
        inner: result.inner.circuit.clone(),
    }))
}

/// Return 1 if the workflow changed the circuit, 0 otherwise, or -1 for NULL.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_changed(ptr: *const CCompileResult) -> i32 {
    if ptr.is_null() {
        return CqlibError::NullPtr as i32;
    }
    let result = unsafe { &*ptr };
    if result.inner.changed { 1 } else { 0 }
}

/// Return the compile mode (0 = Normal, 1 = Enhanced), or -1 for NULL.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_mode(ptr: *const CCompileResult) -> i32 {
    if ptr.is_null() {
        return CqlibError::NullPtr as i32;
    }
    let result = unsafe { &*ptr };
    match result.inner.mode {
        CompileMode::Normal => 0,
        CompileMode::Enhanced => 1,
    }
}

/// Return the number of step reports in the result, or 0 for NULL.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_num_steps(ptr: *const CCompileResult) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let result = unsafe { &*ptr };
    result.inner.steps.len()
}

/// Return the name of step `index` as a heap-allocated C string.
/// Caller must free with `cqlib_string_free`. Returns NULL on out-of-bounds.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_step_name(
    ptr: *const CCompileResult,
    index: usize,
) -> *mut c_char {
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { &*ptr };
    match result.inner.steps.get(index) {
        Some(step) => match CString::new(step.name) {
            Ok(cs) => cs.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        None => std::ptr::null_mut(),
    }
}

/// Return 1 if step `index` changed the circuit, 0 otherwise, -1 for NULL,
/// or -8 when `index` is out of bounds.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_step_changed(ptr: *const CCompileResult, index: usize) -> i32 {
    if ptr.is_null() {
        return CqlibError::NullPtr as i32;
    }
    let result = unsafe { &*ptr };
    match result.inner.steps.get(index) {
        Some(step) => {
            if step.changed && !step.skipped {
                1
            } else {
                0
            }
        }
        None => CqlibError::InvalidParam as i32,
    }
}

/// Return the optional skip or configuration note of step `index` as a
/// heap-allocated C string (free with `cqlib_string_free`).
///
/// Returns NULL when the step record carries no reason, on NULL input, or on
/// an out-of-bounds index.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_step_reason(
    ptr: *const CCompileResult,
    index: usize,
) -> *mut c_char {
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { &*ptr };
    match result
        .inner
        .steps
        .get(index)
        .and_then(|step| step.reason.as_deref())
    {
        Some(reason) => match CString::new(reason) {
            Ok(text) => text.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        None => std::ptr::null_mut(),
    }
}

/// Find the first workflow step report named `name` (the C mirror of
/// `CompileResult::step`).
///
/// Writes the step's raw `changed` and `skipped` flags to the out pointers.
/// Returns 1 when a matching step exists, 0 when no step matches, or -1 on
/// NULL arguments or invalid UTF-8.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_step(
    ptr: *const CCompileResult,
    name: *const c_char,
    out_changed: *mut i32,
    out_skipped: *mut i32,
) -> i32 {
    if ptr.is_null() || name.is_null() || out_changed.is_null() || out_skipped.is_null() {
        return CqlibError::NullPtr as i32;
    }
    let name = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(name) => name,
        Err(_) => return CqlibError::ParseError as i32,
    };
    let result = unsafe { &*ptr };
    match result.inner.step(name) {
        Some(step) => {
            unsafe {
                *out_changed = step.changed as i32;
                *out_skipped = step.skipped as i32;
            }
            1
        }
        None => 0,
    }
}

fn compile_with_device_and_policy_impl(
    api: &str,
    circuit: *const CCircuit,
    mode: u8,
    device: *const CDevice,
    initial_layout: *const CLayout,
    seed: i64,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    catch_ffi_ptr_with(CqlibStatus::CompilerError as i32, || {
        if circuit.is_null() || device.is_null() {
            return set_last_error_ptr(
                CqlibStatus::NullPtr as i32,
                format!("{api}: circuit or device is null"),
            );
        }
        let Ok(mode) = parse_compile_mode(mode, api) else {
            return std::ptr::null_mut();
        };
        let Ok(seed) = parse_compile_seed(seed, api) else {
            return std::ptr::null_mut();
        };
        let initial_layout = if initial_layout.is_null() {
            None
        } else {
            Some(unsafe { (*initial_layout).inner.clone() })
        };
        let target = CompileTarget::Device(DeviceCompileTarget {
            device: unsafe { (*device).inner.clone() },
            initial_layout,
            seed,
        });
        let cfg = CompileConfig {
            mode,
            target,
            resource_policy: resource_policy_or_default(policy),
        };
        let circuit = unsafe { &(*circuit).inner };
        match cqlib_compile(circuit, cfg) {
            Ok(result) => Box::into_raw(Box::new(CCompileResult { inner: result })),
            Err(err) => {
                set_last_error_ptr(CqlibStatus::CompilerError as i32, format!("{api}: {err}"))
            }
        }
    })
}

/// Run the configured compiler workflow for a concrete device target.
///
/// This is the device-target counterpart of [`compile`]: the circuit is
/// routed on the device topology and lowered to the device's ordered native
/// capabilities, so the returned circuit is always accepted by `device`.
///
/// - `mode` is one of the `COMPILE_MODE_*` tags.
/// - `initial_layout` optionally pins the initial logical-to-physical
///   mapping (NULL lets the workflow choose one).
/// - `seed` negative means "no seed" (heuristic default); otherwise it is
///   used as the deterministic device layout/routing seed (`<= u32::MAX`).
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile_with_device(
    circuit: *const CCircuit,
    mode: u8,
    device: *const CDevice,
    initial_layout: *const CLayout,
    seed: i64,
) -> *mut CCompileResult {
    compile_with_device_and_policy_impl(
        "compile_with_device",
        circuit,
        mode,
        device,
        initial_layout,
        seed,
        std::ptr::null(),
    )
}

/// Device-target counterpart of [`compile_with_device`] accepting an optional
/// `CResourcePolicy*` (`NULL` selects `ResourcePolicy::default()`).
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[unsafe(no_mangle)]
pub extern "C" fn compile_with_device_and_policy(
    circuit: *const CCircuit,
    mode: u8,
    device: *const CDevice,
    initial_layout: *const CLayout,
    seed: i64,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    compile_with_device_and_policy_impl(
        "compile_with_device_and_policy",
        circuit,
        mode,
        device,
        initial_layout,
        seed,
        policy,
    )
}

/// Run the configured compiler workflow routing on `device`'s topology while
/// lowering to an explicit standard-gate basis (`CompileTarget::TopologyBasis`).
///
/// - `mode` is one of `COMPILE_MODE_*`.
/// - `initial_layout` may be NULL.
/// - `seed` negative means "no seed"; otherwise must fit in `u32`.
/// - `gate_names` points to `len` non-empty standard-gate names.
/// - `policy` may be NULL to select `ResourcePolicy::default()`.
///
/// Returns a heap-allocated `CCompileResult*`, or NULL on error.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "C" fn compile_with_topology_basis(
    circuit: *const CCircuit,
    mode: u8,
    device: *const CDevice,
    initial_layout: *const CLayout,
    seed: i64,
    gate_names: *const *const c_char,
    len: usize,
    policy: *const CResourcePolicy,
) -> *mut CCompileResult {
    catch_ffi_ptr_with(CqlibStatus::CompilerError as i32, || {
        let api = "compile_with_topology_basis";
        if circuit.is_null() || device.is_null() {
            return set_last_error_ptr(
                CqlibStatus::NullPtr as i32,
                format!("{api}: circuit or device is null"),
            );
        }
        let Ok(mode) = parse_compile_mode(mode, api) else {
            return std::ptr::null_mut();
        };
        let Ok(seed) = parse_compile_seed(seed, api) else {
            return std::ptr::null_mut();
        };
        let Ok(basis) = parse_non_empty_basis(gate_names, len, api) else {
            return std::ptr::null_mut();
        };
        let initial_layout = if initial_layout.is_null() {
            None
        } else {
            Some(unsafe { (*initial_layout).inner.clone() })
        };
        let target = CompileTarget::TopologyBasis {
            device_target: DeviceCompileTarget {
                device: unsafe { (*device).inner.clone() },
                initial_layout,
                seed,
            },
            basis,
        };
        let cfg = CompileConfig {
            mode,
            target,
            resource_policy: resource_policy_or_default(policy),
        };
        let circuit = unsafe { &(*circuit).inner };
        match cqlib_compile(circuit, cfg) {
            Ok(result) => Box::into_raw(Box::new(CCompileResult { inner: result })),
            Err(err) => {
                set_last_error_ptr(CqlibStatus::CompilerError as i32, format!("{api}: {err}"))
            }
        }
    })
}

/// Return the initial logical-to-physical layout recorded by a device-target
/// compilation, as an owned `CLayout*` (free with `layout_free`).
///
/// Returns NULL when the result carries no device metadata (for example
/// after a logical-target compile) or on NULL input.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_initial_layout(ptr: *const CCompileResult) -> *mut CLayout {
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { &*ptr };
    match &result.inner.device_metadata {
        Some(metadata) => Box::into_raw(Box::new(CLayout {
            inner: metadata.initial_layout.clone(),
        })),
        None => std::ptr::null_mut(),
    }
}

/// Return the final logical-to-physical layout recorded by a device-target
/// compilation, as an owned `CLayout*` (free with `layout_free`).
///
/// Returns NULL when the result carries no device metadata (for example
/// after a logical-target compile) or on NULL input.
#[unsafe(no_mangle)]
pub extern "C" fn compile_result_final_layout(ptr: *const CCompileResult) -> *mut CLayout {
    if ptr.is_null() {
        return std::ptr::null_mut();
    }
    let result = unsafe { &*ptr };
    match &result.inner.device_metadata {
        Some(metadata) => Box::into_raw(Box::new(CLayout {
            inner: metadata.final_layout.clone(),
        })),
        None => std::ptr::null_mut(),
    }
}
