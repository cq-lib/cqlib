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

//! Regression tests for FFI memory safety, panic isolation, and runtime
//! semantic invariants in `binding-c`.

use binding_c::circuit::{
    CCircuit, CParameter, checkpoint_free, circuit_checkpoint, circuit_commit, circuit_compose,
    circuit_dag_free, circuit_dag_from_circuit, circuit_dag_op_nodes, circuit_dag_op_nodes_len,
    circuit_dag_operation, circuit_dag_substitute_node_with_dag, circuit_free, circuit_from_qubits,
    circuit_h, circuit_new, circuit_num_operations, circuit_rollback_to, circuit_rx,
    circuit_unitary_with_params, operation_free, operation_params, operation_qubits,
    param_evaluate, param_free, param_parse, param_substitute_many, symbolic_eye,
    symbolic_matrix_apply_gate, symbolic_matrix_apply_single_qubit_gate, symbolic_matrix_free,
    unitary_gate_matrix_for_params,
};
use binding_c::compile::{
    COMPILE_MODE_NORMAL, COMPILE_TARGET_BASIS, COMPILE_TARGET_DEVICE, COMPILE_TARGET_LOGICAL,
    COMPILE_TARGET_TOPOLOGY_BASIS, CTargetBasisCost, CompileConfigC, compile, compile_result_free,
    compile_with_device, decompose_unitary_target_cost_of_fixed_operations,
    decompose_unitary_target_free, decompose_unitary_target_from_standard_gates,
};
use binding_c::device::{
    device_free, device_from_edges, execution_result_finish, execution_result_free,
    execution_result_from_counts, execution_result_new, layout_from_pairs, noise_model_free,
    noise_model_new, topology_add_couplings, topology_free, topology_line,
    topology_remove_couplings,
};
use binding_c::error_mitigation::{
    CErrorMitigation, MITIGATION_ZNE, PROCESS_ZNE_POLYNOMIAL, error_mitigation_free,
    error_mitigation_get_mitigated, error_mitigation_new, error_mitigation_run,
    virtual_distillation_free, virtual_distillation_new,
    virtual_distillation_run_denominator_circuit, virtual_distillation_run_numerator_circuit,
    virtual_distillation_run_vd, zne_fold_circuits, zne_mitigation_free, zne_mitigation_new,
    zne_run_em_sequence, zne_run_em_sequence_with_shots,
};
use binding_c::qis::{
    CHamiltonian, density_matrix_apply_kraus, density_matrix_free, density_matrix_new,
    density_matrix_noise_apply_unitary_gate, density_matrix_noise_free, density_matrix_noise_new,
    hamiltonian_add_term, hamiltonian_free, hamiltonian_new, pauli_string_free, pauli_string_parse,
    stabilizer_free, stabilizer_from_circuit, stabilizer_new, stabilizer_probabilities_len,
    statevector_apply_unitary_gate, statevector_free, statevector_new,
};
use num_complex::Complex64;
use std::cell::Cell;
use std::mem::MaybeUninit;
use std::ptr::{null, null_mut};

#[test]
fn test_param_null_and_nan_guards() {
    assert!(param_evaluate(null(), null()).is_nan());
    let x = param_parse(c"x".as_ptr());
    assert!(!x.is_null());
    // Unbound symbol and invalid bindings string both evaluate to NaN.
    assert!(param_evaluate(x, null()).is_nan());
    assert!(param_evaluate(x, c"not_a_binding".as_ptr()).is_nan());
    assert!((param_evaluate(x, c"x:2.5".as_ptr()) - 2.5).abs() < 1e-12);

    // Top-level NULL arrays with len > 0 must return NULL instead of dereferencing.
    assert!(param_substitute_many(x, null(), null(), 1).is_null());
    let names = [c"x".as_ptr()];
    let values = [x as *const CParameter];
    // Huge len must fail gracefully rather than triggering capacity overflow panic.
    assert!(param_substitute_many(x, names.as_ptr(), values.as_ptr(), usize::MAX).is_null());
    param_free(x);
}

#[test]
fn test_circuit_unitary_with_params_null_element() {
    let c = circuit_new(1);
    let re = [c"1".as_ptr(), c"0".as_ptr(), c"0".as_ptr(), c"1".as_ptr()];
    let names = [null()];
    let qubits = [0u32];
    let rc = circuit_unitary_with_params(
        c,
        c"U".as_ptr(),
        1,
        re.as_ptr(),
        null(),
        names.as_ptr(),
        1,
        qubits.as_ptr(),
        1,
        null(),
        0,
    );
    assert_eq!(rc, -1);
    circuit_free(c);
}

#[test]
fn test_nullable_estimator_callbacks_and_fold_levels() {
    let c = circuit_new(1);
    assert_eq!(circuit_h(c, 0), 0);
    let h = hamiltonian_new(1);
    let ps = pauli_string_parse(c"Z".as_ptr());
    assert!(!ps.is_null());
    assert_eq!(hamiltonian_add_term(h, ps, 1.0, 0.0), 0);
    pauli_string_free(ps);

    // Negative and overflow-prone fold levels are rejected consistently.
    let neg = [-1i32];
    assert!(zne_mitigation_new(c, neg.as_ptr(), 1).is_null());
    assert!(error_mitigation_new(c, MITIGATION_ZNE, neg.as_ptr(), 1, 0).is_null());
    let huge = [i32::MAX];
    assert!(zne_mitigation_new(c, huge.as_ptr(), 1).is_null());
    assert!(error_mitigation_new(c, MITIGATION_ZNE, huge.as_ptr(), 1, 0).is_null());

    let levels = [0i32, 1];
    let em = error_mitigation_new(c, MITIGATION_ZNE, levels.as_ptr(), 2, 0);
    assert!(!em.is_null());
    assert_eq!(error_mitigation_run(em, MITIGATION_ZNE, h, 0, 0, None), -1);
    error_mitigation_free(em);

    let zne = zne_mitigation_new(c, levels.as_ptr(), 2);
    assert!(!zne.is_null());
    let mut seq = [0.0f64; 2];
    assert_eq!(
        zne_run_em_sequence(zne, null(), h, None, seq.as_mut_ptr(), 2),
        -1
    );
    assert_eq!(
        zne_run_em_sequence_with_shots(zne, null(), h, 10, None, seq.as_mut_ptr(), 2),
        -1
    );
    zne_mitigation_free(zne);

    let vd = virtual_distillation_new(c, 2);
    assert!(!vd.is_null());
    let mut mean = 0.0;
    let mut var = 0.0;
    assert_eq!(
        virtual_distillation_run_numerator_circuit(vd, h, 10, None, &mut mean, &mut var),
        -1
    );
    assert_eq!(
        virtual_distillation_run_denominator_circuit(vd, 10, None, &mut mean, &mut var),
        -1
    );
    assert_eq!(
        virtual_distillation_run_vd(vd, h, 10, 10, None, &mut mean, &mut var),
        -1
    );
    virtual_distillation_free(vd);

    hamiltonian_free(h);
    circuit_free(c);
}

thread_local! {
    static REENTRY_EM: Cell<*mut CErrorMitigation> = const { Cell::new(null_mut()) };
    static REENTRY_STATUS: Cell<i32> = const { Cell::new(0) };
}

extern "C" fn reentrant_estimator(
    _circuit: *const CCircuit,
    _hamiltonian: *const CHamiltonian,
    _shots: usize,
    expectation: *mut f64,
    variance: *mut f64,
) {
    let em = REENTRY_EM.with(Cell::get);
    let mut m = 0.0;
    let mut v = 0.0;
    let rc = error_mitigation_get_mitigated(em, PROCESS_ZNE_POLYNOMIAL, 0, &mut m, &mut v);
    REENTRY_STATUS.with(|s| s.set(rc));
    // Attempting to free the active handle inside the callback must not UAF.
    error_mitigation_free(em);
    unsafe {
        *expectation = 0.5;
        *variance = 0.01;
    }
}

#[test]
fn test_error_mitigation_reentry_guard() {
    let c = circuit_new(1);
    assert_eq!(circuit_h(c, 0), 0);
    let h = hamiltonian_new(1);
    let ps = pauli_string_parse(c"Z".as_ptr());
    assert!(!ps.is_null());
    assert_eq!(hamiltonian_add_term(h, ps, 1.0, 0.0), 0);
    pauli_string_free(ps);
    let levels = [0i32, 1];
    let em = error_mitigation_new(c, MITIGATION_ZNE, levels.as_ptr(), 2, 0);
    assert!(!em.is_null());

    REENTRY_EM.with(|cell| cell.set(em));
    REENTRY_STATUS.with(|cell| cell.set(0));
    assert_eq!(
        error_mitigation_run(em, MITIGATION_ZNE, h, 0, 0, Some(reentrant_estimator)),
        0
    );
    assert_eq!(REENTRY_STATUS.with(Cell::get), -8);
    REENTRY_EM.with(|cell| cell.set(null_mut()));

    // Handle is still alive and valid after the callback finishes.
    let mut m = f64::NAN;
    let mut v = f64::NAN;
    assert_eq!(
        error_mitigation_get_mitigated(em, PROCESS_ZNE_POLYNOMIAL, 1, &mut m, &mut v),
        0
    );
    assert!(m.is_finite());

    error_mitigation_free(em);
    hamiltonian_free(h);
    circuit_free(c);
}

#[test]
fn test_self_aliasing_operations_safe() {
    // 1. circuit_compose(c, c, ...)
    let c = circuit_new(1);
    assert_eq!(circuit_h(c, 0), 0);
    assert_eq!(circuit_compose(c, c, null(), 0), 0);
    assert_eq!(circuit_num_operations(c), 2);
    circuit_free(c);

    // 2. symbolic_matrix self-application
    let m = symbolic_eye(2);
    let bits = [0usize];
    assert_eq!(symbolic_matrix_apply_gate(m, m, bits.as_ptr(), 1), 0);
    assert_eq!(symbolic_matrix_apply_single_qubit_gate(m, m, 0), 0);
    symbolic_matrix_free(m);

    // 3. DAG self-substitution
    let c2 = circuit_new(1);
    assert_eq!(circuit_h(c2, 0), 0);
    let dag = circuit_dag_from_circuit(c2);
    assert!(!dag.is_null());
    let n_nodes = circuit_dag_op_nodes_len(dag);
    let mut nodes = vec![0u32; n_nodes];
    circuit_dag_op_nodes(dag, nodes.as_mut_ptr(), n_nodes);
    assert_eq!(n_nodes, 1);
    assert_eq!(circuit_dag_substitute_node_with_dag(dag, nodes[0], dag), 0);
    circuit_dag_free(dag);
    circuit_free(c2);
}

#[test]
fn test_uninit_output_buffers_and_overlap_check() {
    let c = circuit_new(1);
    assert_eq!(circuit_rx(c, 0, 1.25), 0);
    let dag = circuit_dag_from_circuit(c);
    let mut op_nodes = [0u32; 1];
    assert_eq!(circuit_dag_op_nodes(dag, op_nodes.as_mut_ptr(), 1), 0);
    let op = circuit_dag_operation(dag, op_nodes[0]);
    circuit_dag_free(dag);
    assert!(!op.is_null());

    // Uninitialized stack buffers must work without UB (cast whole-array pointers
    // so provenance covers the entire buffer, not just element 0).
    let mut q_buf = [MaybeUninit::<u32>::uninit(); 1];
    assert_eq!(operation_qubits(op, q_buf.as_mut_ptr().cast::<u32>(), 1), 0);
    assert_eq!(unsafe { q_buf[0].assume_init() }, 0);

    let mut tag_buf = [MaybeUninit::<u32>::uninit(); 1];
    let mut val_buf = [MaybeUninit::<f64>::uninit(); 1];
    assert_eq!(
        operation_params(
            op,
            tag_buf.as_mut_ptr().cast::<u32>(),
            val_buf.as_mut_ptr().cast::<f64>(),
            1
        ),
        0
    );
    assert_eq!(unsafe { val_buf[0].assume_init() }, 1.25);

    // Overlapping output buffers must be rejected.
    let mut shared = [0.0f64; 2];
    let tags_ptr = shared.as_mut_ptr().cast::<u32>();
    let vals_ptr = shared.as_mut_ptr();
    assert_eq!(operation_params(op, tags_ptr, vals_ptr, 1), -8);
    operation_free(op);

    // unitary_gate_matrix_for_params with uninit output buffer.
    let eye = symbolic_eye(2);
    let mut out_mat = [MaybeUninit::<Complex64>::uninit(); 4];
    assert_eq!(
        unitary_gate_matrix_for_params(
            eye,
            null(),
            0,
            null(),
            0,
            out_mat.as_mut_ptr().cast::<Complex64>(),
            4
        ),
        0
    );
    assert_eq!(
        unsafe { out_mat[0].assume_init() },
        Complex64::new(1.0, 0.0)
    );
    symbolic_matrix_free(eye);

    // zne_fold_circuits with uninit output buffer.
    let levels = [0i32, 1];
    let zne = zne_mitigation_new(c, levels.as_ptr(), 2);
    let mut folded = [MaybeUninit::<*mut CCircuit>::uninit(); 2];
    assert_eq!(
        zne_fold_circuits(zne, null(), folded.as_mut_ptr().cast::<*mut CCircuit>(), 2),
        0
    );
    for slot in folded {
        let ptr = unsafe { slot.assume_init() };
        assert!(!ptr.is_null());
        circuit_free(ptr);
    }
    zne_mitigation_free(zne);
    circuit_free(c);
}

#[test]
fn test_slice_overflow_and_arity_bounds() {
    let sv = statevector_new(1);
    let q = [0u32];
    let dummy = Complex64::new(1.0, 0.0);
    let huge_dim = usize::MAX / 2;
    assert_eq!(
        statevector_apply_unitary_gate(sv, q.as_ptr(), 1, &dummy, huge_dim),
        -8
    );
    statevector_free(sv);

    let dm = density_matrix_new(1);
    assert_eq!(
        density_matrix_apply_kraus(dm, &dummy, 1, huge_dim, q.as_ptr(), 1),
        -8
    );
    density_matrix_free(dm);

    let nm = noise_model_new();
    let dmn = density_matrix_noise_new(1, nm);
    assert_eq!(
        density_matrix_noise_apply_unitary_gate(dmn, q.as_ptr(), 1, &dummy, huge_dim),
        -8
    );
    density_matrix_noise_free(dmn);
    noise_model_free(nm);

    // Oversized VD copies must be rejected before width multiplication can overflow.
    let c_vd = circuit_new(2);
    assert!(virtual_distillation_new(c_vd, usize::MAX).is_null());
    circuit_free(c_vd);

    let one_u32 = 0u32;
    let wrap_pairs = (usize::MAX / 2) + 1;
    assert!(layout_from_pairs(&one_u32, wrap_pairs, 2).is_null());
    assert!(device_from_edges(c"dev".as_ptr(), 2, &one_u32, wrap_pairs).is_null());
    let line_q = [0u32, 1];
    let topo = topology_line(line_q.as_ptr(), 2);
    assert_eq!(
        topology_add_couplings(topo, &one_u32, wrap_pairs, null()),
        -8
    );
    assert_eq!(topology_remove_couplings(topo, &one_u32, wrap_pairs), -8);
    topology_free(topo);

    // Bogus qubit_counts (> gate arity) must be rejected before reading qubit_ids.
    let basis = [c"H".as_ptr()];
    let target = decompose_unitary_target_from_standard_gates(basis.as_ptr(), 1, null(), 0, 0);
    assert!(!target.is_null());
    let ids = [0u32];
    let bad_counts = [2u32];
    let mut cost = CTargetBasisCost {
        two_qubit_ops: 0,
        depth: 0,
        total_ops: 0,
        parameterized_ops: 0,
    };
    assert_eq!(
        decompose_unitary_target_cost_of_fixed_operations(
            target,
            basis.as_ptr(),
            ids.as_ptr(),
            bad_counts.as_ptr(),
            1,
            &mut cost,
        ),
        -8
    );
    decompose_unitary_target_free(target);
}

#[test]
fn test_stabilizer_zero_qubit_and_prob_len_cap() {
    let empty = circuit_new(0);
    assert!(stabilizer_from_circuit(empty).is_null());
    circuit_free(empty);

    let big = stabilizer_new(21);
    assert!(!big.is_null());
    assert_eq!(stabilizer_probabilities_len(big), 0);
    stabilizer_free(big);
}

#[test]
fn test_checkpoint_circuit_ownership_and_sparse_qubits() {
    // 1. Cross-circuit checkpoint must be rejected without mutating target or consuming token.
    let a = circuit_new(1);
    let cp = circuit_checkpoint(a);
    assert!(!cp.is_null());

    let b = circuit_new(1);
    assert_eq!(circuit_h(b, 0), 0);
    assert_eq!(circuit_rollback_to(b, cp), -3);
    assert_eq!(circuit_commit(b, cp), -3);
    assert_eq!(circuit_num_operations(b), 1);

    // Token is still valid and can be freed or committed on circuit A.
    checkpoint_free(cp);

    // Stale checkpoint on the same circuit after an earlier rollback must be rejected.
    let cp1 = circuit_checkpoint(a);
    assert_eq!(circuit_h(a, 0), 0);
    let cp2 = circuit_checkpoint(a);
    assert_eq!(circuit_rollback_to(a, cp1), 0);
    assert_eq!(circuit_rollback_to(a, cp2), -3);
    checkpoint_free(cp2);

    circuit_free(b);
    circuit_free(a);

    // 2. Sparse qubit IDs created via circuit_from_qubits must work with gate APIs.
    let sparse_ids = [5u32];
    let sparse = circuit_from_qubits(sparse_ids.as_ptr(), 1);
    assert!(!sparse.is_null());
    assert_eq!(circuit_h(sparse, 5), 0);
    assert_eq!(circuit_h(sparse, 0), -2);
    circuit_free(sparse);
}

#[test]
fn test_execution_result_width_and_count_overflow() {
    // Mismatched bitstring width must fail.
    let bad_bits = [c"0".as_ptr(), c"10".as_ptr()];
    let counts = [1u64, 1u64];
    assert!(
        execution_result_from_counts(c"t".as_ptr(), 1, 2, bad_bits.as_ptr(), counts.as_ptr(), 2)
            .is_null()
    );

    // Overflowing duplicate counts and overflowing cross-bitstring totals must fail.
    let dup_bits = [c"0".as_ptr(), c"0".as_ptr()];
    let distinct_bits = [c"0".as_ptr(), c"1".as_ptr()];
    let overflow_counts = [u64::MAX, 1u64];
    assert!(
        execution_result_from_counts(
            c"t".as_ptr(),
            1,
            2,
            dup_bits.as_ptr(),
            overflow_counts.as_ptr(),
            2
        )
        .is_null()
    );
    assert!(
        execution_result_from_counts(
            c"t".as_ptr(),
            1,
            2,
            distinct_bits.as_ptr(),
            overflow_counts.as_ptr(),
            2
        )
        .is_null()
    );

    let q0 = [0u32];
    let er = execution_result_new(c"t".as_ptr(), q0.as_ptr(), 1, 2, null());
    assert!(!er.is_null());
    assert_eq!(
        execution_result_finish(er, bad_bits.as_ptr(), counts.as_ptr(), 2),
        -8
    );
    assert_eq!(
        execution_result_finish(er, dup_bits.as_ptr(), overflow_counts.as_ptr(), 2),
        -8
    );
    assert_eq!(
        execution_result_finish(er, distinct_bits.as_ptr(), overflow_counts.as_ptr(), 2),
        -8
    );
    execution_result_free(er);
}

#[test]
fn test_compile_rejects_unsupported_targets_and_oversized_seed() {
    let c = circuit_new(1);
    assert_eq!(circuit_h(c, 0), 0);

    for bad_target in [
        COMPILE_TARGET_BASIS,
        COMPILE_TARGET_DEVICE,
        COMPILE_TARGET_TOPOLOGY_BASIS,
        255u8,
    ] {
        let cfg = CompileConfigC {
            mode: COMPILE_MODE_NORMAL,
            target: bad_target,
            allow_dirty_ancilla: 0,
            allow_clean_ancilla: 0,
            _reserved: [0; 4],
        };
        assert!(compile(c, cfg).is_null());
    }

    let ok_cfg = CompileConfigC {
        mode: COMPILE_MODE_NORMAL,
        target: COMPILE_TARGET_LOGICAL,
        allow_dirty_ancilla: 0,
        allow_clean_ancilla: 0,
        _reserved: [0; 4],
    };
    let ok = compile(c, ok_cfg);
    assert!(!ok.is_null());
    compile_result_free(ok);

    // Seed > u32::MAX must be explicitly rejected rather than silently becoming None.
    let dev = device_from_edges(c"d".as_ptr(), 1, null(), 0);
    assert!(!dev.is_null());
    assert!(
        compile_with_device(c, COMPILE_MODE_NORMAL, dev, null(), (u32::MAX as i64) + 1).is_null()
    );
    device_free(dev);
    circuit_free(c);
}
