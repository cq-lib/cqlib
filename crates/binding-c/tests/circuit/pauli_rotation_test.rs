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

use binding_c::circuit::{
    CCircuit, CParameter, circuit_free, circuit_index, circuit_new, circuit_num_operations,
    circuit_pauli_rxx, circuit_pauli_rxx_param, circuit_pauli_rxy, circuit_pauli_rxy_param,
    circuit_pauli_rxz, circuit_pauli_rxz_param, circuit_pauli_ryx, circuit_pauli_ryx_param,
    circuit_pauli_ryy, circuit_pauli_ryy_param, circuit_pauli_ryz, circuit_pauli_ryz_param,
    circuit_pauli_rzx, circuit_pauli_rzx_param, circuit_pauli_rzy, circuit_pauli_rzy_param,
    circuit_pauli_rzz, circuit_pauli_rzz_param, operation_free, operation_name, operation_new,
    param_free, param_parse, value_operation_free, value_operation_name,
};
use binding_c::cqlib_string_free;
use binding_c::qis::{
    CDensityMatrix, CDensityMatrixNoise, CStatevector, density_matrix_apply_h,
    density_matrix_apply_pauli_rxx, density_matrix_apply_pauli_rxy, density_matrix_apply_pauli_rxz,
    density_matrix_apply_pauli_ryx, density_matrix_apply_pauli_ryy, density_matrix_apply_pauli_ryz,
    density_matrix_apply_pauli_rzx, density_matrix_apply_pauli_rzy, density_matrix_apply_pauli_rzz,
    density_matrix_free, density_matrix_new, density_matrix_noise_apply_h,
    density_matrix_noise_apply_pauli_rxx, density_matrix_noise_apply_pauli_rxy,
    density_matrix_noise_apply_pauli_rxz, density_matrix_noise_apply_pauli_ryx,
    density_matrix_noise_apply_pauli_ryy, density_matrix_noise_apply_pauli_ryz,
    density_matrix_noise_apply_pauli_rzx, density_matrix_noise_apply_pauli_rzy,
    density_matrix_noise_apply_pauli_rzz, density_matrix_noise_free, density_matrix_noise_new,
    density_matrix_noise_probabilities, density_matrix_probabilities, statevector_apply_h,
    statevector_apply_pauli_rxx, statevector_apply_pauli_rxy, statevector_apply_pauli_rxz,
    statevector_apply_pauli_ryx, statevector_apply_pauli_ryy, statevector_apply_pauli_ryz,
    statevector_apply_pauli_rzx, statevector_apply_pauli_rzy, statevector_apply_pauli_rzz,
    statevector_free, statevector_new, statevector_probabilities,
};
use std::ffi::{CStr, CString};
use std::ptr;

type CircuitNumericFn = extern "C" fn(*mut CCircuit, u32, u32, f64) -> i32;
type CircuitParamFn = extern "C" fn(*mut CCircuit, u32, u32, *const CParameter) -> i32;
type StatevectorFn = extern "C" fn(*mut CStatevector, u32, u32, f64) -> i32;
type DensityMatrixFn = extern "C" fn(*mut CDensityMatrix, u32, u32, f64) -> i32;
type DensityMatrixNoiseFn = extern "C" fn(*mut CDensityMatrixNoise, u32, u32, f64) -> i32;

fn take_c_string(ptr: *mut std::os::raw::c_char) -> String {
    assert!(!ptr.is_null());
    let s = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .expect("valid UTF-8")
        .to_string();
    cqlib_string_free(ptr);
    s
}

#[test]
fn all_nine_canonical_circuit_and_param_symbols() {
    let entries: [(&str, CircuitNumericFn, CircuitParamFn); 9] = [
        ("PauliRXX", circuit_pauli_rxx, circuit_pauli_rxx_param),
        ("PauliRXY", circuit_pauli_rxy, circuit_pauli_rxy_param),
        ("PauliRXZ", circuit_pauli_rxz, circuit_pauli_rxz_param),
        ("PauliRYX", circuit_pauli_ryx, circuit_pauli_ryx_param),
        ("PauliRYY", circuit_pauli_ryy, circuit_pauli_ryy_param),
        ("PauliRYZ", circuit_pauli_ryz, circuit_pauli_ryz_param),
        ("PauliRZX", circuit_pauli_rzx, circuit_pauli_rzx_param),
        ("PauliRZY", circuit_pauli_rzy, circuit_pauli_rzy_param),
        ("PauliRZZ", circuit_pauli_rzz, circuit_pauli_rzz_param),
    ];

    let theta = CString::new("theta").unwrap();
    let param = param_parse(theta.as_ptr());
    assert!(!param.is_null());

    let circuit = circuit_new(2);
    for (idx, (expected_name, num_fn, param_fn)) in entries.iter().enumerate() {
        assert_eq!(num_fn(circuit, 0, 1, 0.3), 0);
        assert_eq!(num_fn(circuit, 0, 1, f64::NAN), -3);
        assert_eq!(num_fn(circuit, 0, 5, 0.3), -2);
        assert_eq!(num_fn(ptr::null_mut(), 0, 1, 0.3), -1);

        assert_eq!(param_fn(circuit, 0, 1, param), 0);
        assert_eq!(param_fn(circuit, 0, 1, ptr::null()), -1);
        assert_eq!(param_fn(circuit, 0, 5, param), -2);

        let vop_num = circuit_index(circuit, idx * 2);
        assert_eq!(take_c_string(value_operation_name(vop_num)), *expected_name);
        value_operation_free(vop_num);

        let vop_param = circuit_index(circuit, idx * 2 + 1);
        assert_eq!(
            take_c_string(value_operation_name(vop_param)),
            *expected_name
        );
        value_operation_free(vop_param);
    }

    assert_eq!(circuit_num_operations(circuit), 18);
    circuit_free(circuit);
    param_free(param);
}

#[test]
fn all_nine_canonical_qis_symbols() {
    let entries: [(StatevectorFn, DensityMatrixFn, DensityMatrixNoiseFn); 9] = [
        (
            statevector_apply_pauli_rxx,
            density_matrix_apply_pauli_rxx,
            density_matrix_noise_apply_pauli_rxx,
        ),
        (
            statevector_apply_pauli_rxy,
            density_matrix_apply_pauli_rxy,
            density_matrix_noise_apply_pauli_rxy,
        ),
        (
            statevector_apply_pauli_rxz,
            density_matrix_apply_pauli_rxz,
            density_matrix_noise_apply_pauli_rxz,
        ),
        (
            statevector_apply_pauli_ryx,
            density_matrix_apply_pauli_ryx,
            density_matrix_noise_apply_pauli_ryx,
        ),
        (
            statevector_apply_pauli_ryy,
            density_matrix_apply_pauli_ryy,
            density_matrix_noise_apply_pauli_ryy,
        ),
        (
            statevector_apply_pauli_ryz,
            density_matrix_apply_pauli_ryz,
            density_matrix_noise_apply_pauli_ryz,
        ),
        (
            statevector_apply_pauli_rzx,
            density_matrix_apply_pauli_rzx,
            density_matrix_noise_apply_pauli_rzx,
        ),
        (
            statevector_apply_pauli_rzy,
            density_matrix_apply_pauli_rzy,
            density_matrix_noise_apply_pauli_rzy,
        ),
        (
            statevector_apply_pauli_rzz,
            density_matrix_apply_pauli_rzz,
            density_matrix_noise_apply_pauli_rzz,
        ),
    ];

    for (sv_fn, dm_fn, dmn_fn) in entries {
        let sv = statevector_new(2);
        let dm = density_matrix_new(2);
        let dmn = density_matrix_noise_new(2, ptr::null());

        assert_eq!(statevector_apply_h(sv, 0), 0);
        assert_eq!(density_matrix_apply_h(dm, 0), 0);
        assert_eq!(density_matrix_noise_apply_h(dmn, 0), 0);

        assert_eq!(sv_fn(sv, 0, 1, 0.45), 0);
        assert_eq!(dm_fn(dm, 0, 1, 0.45), 0);
        assert_eq!(dmn_fn(dmn, 0, 1, 0.45), 0);

        assert_eq!(sv_fn(sv, 0, 1, f64::NAN), -8);
        assert_eq!(dm_fn(dm, 0, 1, f64::INFINITY), -8);
        assert_eq!(dmn_fn(dmn, 0, 1, f64::NEG_INFINITY), -8);

        let mut sv_p = [0.0_f64; 4];
        let mut dm_p = [0.0_f64; 4];
        let mut dmn_p = [0.0_f64; 4];
        assert_eq!(statevector_probabilities(sv, sv_p.as_mut_ptr(), 4), 0);
        assert_eq!(density_matrix_probabilities(dm, dm_p.as_mut_ptr(), 4), 0);
        assert_eq!(
            density_matrix_noise_probabilities(dmn, dmn_p.as_mut_ptr(), 4),
            0
        );
        for i in 0..4 {
            assert!((sv_p[i] - dm_p[i]).abs() < 1e-12);
            assert!((sv_p[i] - dmn_p[i]).abs() < 1e-12);
        }

        statevector_free(sv);
        density_matrix_free(dm);
        density_matrix_noise_free(dmn);
    }
}

#[allow(deprecated)]
mod legacy_compat {
    use super::{DensityMatrixFn, DensityMatrixNoiseFn, StatevectorFn};
    use binding_c::circuit::{
        circuit_free, circuit_new, circuit_num_operations, circuit_rxx, circuit_rxx_param,
        circuit_ryy, circuit_ryy_param, circuit_rzx, circuit_rzx_param, circuit_rzz,
        circuit_rzz_param, param_free, param_parse,
    };
    use binding_c::qis::{
        density_matrix_apply_h, density_matrix_apply_pauli_rxx, density_matrix_apply_pauli_ryy,
        density_matrix_apply_pauli_rzx, density_matrix_apply_pauli_rzz, density_matrix_apply_rxx,
        density_matrix_apply_ryy, density_matrix_apply_rzx, density_matrix_apply_rzz,
        density_matrix_free, density_matrix_new, density_matrix_noise_apply_h,
        density_matrix_noise_apply_pauli_rxx, density_matrix_noise_apply_pauli_ryy,
        density_matrix_noise_apply_pauli_rzx, density_matrix_noise_apply_pauli_rzz,
        density_matrix_noise_apply_rxx, density_matrix_noise_apply_ryy,
        density_matrix_noise_apply_rzx, density_matrix_noise_apply_rzz, density_matrix_noise_free,
        density_matrix_noise_new, density_matrix_noise_probabilities, density_matrix_probabilities,
        statevector_apply_h, statevector_apply_pauli_rxx, statevector_apply_pauli_ryy,
        statevector_apply_pauli_rzx, statevector_apply_pauli_rzz, statevector_apply_rxx,
        statevector_apply_ryy, statevector_apply_rzx, statevector_apply_rzz, statevector_free,
        statevector_new, statevector_probabilities,
    };
    use std::ffi::CString;
    use std::ptr;

    #[test]
    fn all_twenty_legacy_symbols_match_canonical() {
        let theta = CString::new("theta").unwrap();
        let param = param_parse(theta.as_ptr());
        let qc = circuit_new(2);
        assert_eq!(circuit_rxx(qc, 0, 1, 0.2), 0);
        assert_eq!(circuit_ryy(qc, 0, 1, 0.2), 0);
        assert_eq!(circuit_rzx(qc, 0, 1, 0.2), 0);
        assert_eq!(circuit_rzz(qc, 0, 1, 0.2), 0);
        assert_eq!(circuit_rxx_param(qc, 0, 1, param), 0);
        assert_eq!(circuit_ryy_param(qc, 0, 1, param), 0);
        assert_eq!(circuit_rzx_param(qc, 0, 1, param), 0);
        assert_eq!(circuit_rzz_param(qc, 0, 1, param), 0);
        assert_eq!(circuit_num_operations(qc), 8);
        circuit_free(qc);
        param_free(param);

        let pairs: [(
            StatevectorFn,
            StatevectorFn,
            DensityMatrixFn,
            DensityMatrixFn,
            DensityMatrixNoiseFn,
            DensityMatrixNoiseFn,
        ); 4] = [
            (
                statevector_apply_rxx,
                statevector_apply_pauli_rxx,
                density_matrix_apply_rxx,
                density_matrix_apply_pauli_rxx,
                density_matrix_noise_apply_rxx,
                density_matrix_noise_apply_pauli_rxx,
            ),
            (
                statevector_apply_ryy,
                statevector_apply_pauli_ryy,
                density_matrix_apply_ryy,
                density_matrix_apply_pauli_ryy,
                density_matrix_noise_apply_ryy,
                density_matrix_noise_apply_pauli_ryy,
            ),
            (
                statevector_apply_rzx,
                statevector_apply_pauli_rzx,
                density_matrix_apply_rzx,
                density_matrix_apply_pauli_rzx,
                density_matrix_noise_apply_rzx,
                density_matrix_noise_apply_pauli_rzx,
            ),
            (
                statevector_apply_rzz,
                statevector_apply_pauli_rzz,
                density_matrix_apply_rzz,
                density_matrix_apply_pauli_rzz,
                density_matrix_noise_apply_rzz,
                density_matrix_noise_apply_pauli_rzz,
            ),
        ];

        for (sv_old, sv_new, dm_old, dm_new, dmn_old, dmn_new) in pairs {
            let a = statevector_new(2);
            let b = statevector_new(2);
            statevector_apply_h(a, 0);
            statevector_apply_h(b, 0);
            assert_eq!(sv_old(a, 0, 1, 0.35), 0);
            assert_eq!(sv_new(b, 0, 1, 0.35), 0);
            let (mut pa, mut pb) = ([0.0; 4], [0.0; 4]);
            statevector_probabilities(a, pa.as_mut_ptr(), 4);
            statevector_probabilities(b, pb.as_mut_ptr(), 4);
            for i in 0..4 {
                assert!((pa[i] - pb[i]).abs() < 1e-12);
            }
            statevector_free(a);
            statevector_free(b);

            let a = density_matrix_new(2);
            let b = density_matrix_new(2);
            density_matrix_apply_h(a, 0);
            density_matrix_apply_h(b, 0);
            assert_eq!(dm_old(a, 0, 1, 0.35), 0);
            assert_eq!(dm_new(b, 0, 1, 0.35), 0);
            density_matrix_probabilities(a, pa.as_mut_ptr(), 4);
            density_matrix_probabilities(b, pb.as_mut_ptr(), 4);
            for i in 0..4 {
                assert!((pa[i] - pb[i]).abs() < 1e-12);
            }
            density_matrix_free(a);
            density_matrix_free(b);

            let a = density_matrix_noise_new(2, ptr::null());
            let b = density_matrix_noise_new(2, ptr::null());
            density_matrix_noise_apply_h(a, 0);
            density_matrix_noise_apply_h(b, 0);
            assert_eq!(dmn_old(a, 0, 1, 0.35), 0);
            assert_eq!(dmn_new(b, 0, 1, 0.35), 0);
            density_matrix_noise_probabilities(a, pa.as_mut_ptr(), 4);
            density_matrix_noise_probabilities(b, pb.as_mut_ptr(), 4);
            for i in 0..4 {
                assert!((pa[i] - pb[i]).abs() < 1e-12);
            }
            density_matrix_noise_free(a);
            density_matrix_noise_free(b);
        }
    }
}

#[test]
fn operation_new_resolves_all_nine_pauli_names_and_preserves_case_contract() {
    let qubits = [0_u32, 1_u32];
    let params = [0.5_f64];

    for (input, expected) in [
        ("PauliRXX", "PauliRXX"),
        ("PauliRXY", "PauliRXY"),
        ("PauliRXZ", "PauliRXZ"),
        ("PauliRYX", "PauliRYX"),
        ("PauliRYY", "PauliRYY"),
        ("PauliRYZ", "PauliRYZ"),
        ("PauliRZX", "PauliRZX"),
        ("PauliRZY", "PauliRZY"),
        ("PauliRZZ", "PauliRZZ"),
        ("PAULI_RXY", "PauliRXY"),
        ("PAULI_RZZ", "PauliRZZ"),
        ("RXX", "PauliRXX"),
        ("RYY", "PauliRYY"),
        ("RZX", "PauliRZX"),
        ("RZZ", "PauliRZZ"),
        ("fSim", "FSIM"),
        ("FSIM", "FSIM"),
    ] {
        let name_c = CString::new(input).unwrap();
        let op = operation_new(name_c.as_ptr(), qubits.as_ptr(), 2, params.as_ptr(), 1);
        assert!(!op.is_null(), "expected {input} to resolve");
        assert_eq!(take_c_string(operation_name(op)), expected);
        operation_free(op);
    }

    // RXY stays 1-qubit, 2-param
    let rxy_c = CString::new("RXY").unwrap();
    let rxy_q = [0_u32];
    let rxy_p = [0.3_f64, 0.7_f64];
    let op = operation_new(rxy_c.as_ptr(), rxy_q.as_ptr(), 1, rxy_p.as_ptr(), 2);
    assert!(!op.is_null());
    assert_eq!(take_c_string(operation_name(op)), "RXY");
    operation_free(op);

    // Rejected: bare newly added names & lowercase names (case-sensitive C contract)
    for bad in ["RXZ", "RYX", "RYZ", "RZY", "cx", "rxx", "paulirxx"] {
        let bad_c = CString::new(bad).unwrap();
        let op = operation_new(bad_c.as_ptr(), qubits.as_ptr(), 2, params.as_ptr(), 1);
        assert!(op.is_null(), "expected {bad} to be rejected");
    }
}
