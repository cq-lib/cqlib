//! Integration tests for the compiler workflow C ABI.

#![allow(dead_code)]

use binding_c::circuit::{circuit_cx, circuit_free, circuit_h, circuit_new, circuit_num_qubits};
use binding_c::compile::*;
use binding_c::device::layout_free;

fn logical_config(mode: u8) -> CompileConfigC {
    CompileConfigC {
        mode,
        target: COMPILE_TARGET_LOGICAL,
        allow_dirty_ancilla: 0,
        allow_clean_ancilla: 0,
        _reserved: [0; 4],
    }
}

fn build_bell_circuit() -> *mut binding_c::circuit::CCircuit {
    let circuit = circuit_new(2);
    assert!(!circuit.is_null());
    assert_eq!(circuit_h(circuit, 0), 0);
    assert_eq!(circuit_cx(circuit, 0, 1), 0);
    circuit
}

#[test]
fn test_workflow_new_and_free() {
    let workflow = compiler_workflow_new(logical_config(COMPILE_MODE_NORMAL));
    assert!(
        !workflow.is_null(),
        "logical config should build a workflow"
    );
    compiler_workflow_free(workflow);

    // Enhanced mode is also accepted.
    let workflow = compiler_workflow_new(logical_config(COMPILE_MODE_ENHANCED));
    assert!(!workflow.is_null());
    compiler_workflow_free(workflow);

    // Invalid mode and unsupported target tags return NULL.
    assert!(compiler_workflow_new(logical_config(42)).is_null());

    let mut config = logical_config(COMPILE_MODE_NORMAL);
    config.target = COMPILE_TARGET_DEVICE;
    assert!(compiler_workflow_new(config).is_null());

    // Freeing NULL is allowed.
    compiler_workflow_free(std::ptr::null_mut());
}

#[test]
fn test_workflow_run_logical() {
    let circuit = build_bell_circuit();
    let workflow = compiler_workflow_new(logical_config(COMPILE_MODE_ENHANCED));
    assert!(!workflow.is_null());

    let result = compiler_workflow_run(workflow, circuit);
    assert!(!result.is_null(), "workflow run should succeed");
    assert_eq!(compile_result_mode(result), COMPILE_MODE_ENHANCED as i32);
    assert!(compile_result_num_steps(result) > 0);

    let optimized = compile_result_circuit(result);
    assert!(!optimized.is_null());
    assert_eq!(circuit_num_qubits(optimized), 2);
    circuit_free(optimized);

    // The workflow is reusable: a second run on the same circuit works.
    let second = compiler_workflow_run(workflow, circuit);
    assert!(!second.is_null());
    compile_result_free(second);

    compile_result_free(result);
    compiler_workflow_free(workflow);
    circuit_free(circuit);
}

#[test]
fn test_workflow_run_null_arguments() {
    let circuit = build_bell_circuit();
    let workflow = compiler_workflow_new(logical_config(COMPILE_MODE_NORMAL));
    assert!(!workflow.is_null());

    assert!(compiler_workflow_run(std::ptr::null(), circuit).is_null());
    assert!(compiler_workflow_run(workflow, std::ptr::null()).is_null());

    compiler_workflow_free(workflow);
    circuit_free(circuit);
}

#[test]
fn test_device_metadata_accessors_logical_compile_is_empty() {
    let circuit = build_bell_circuit();
    let workflow = compiler_workflow_new(logical_config(COMPILE_MODE_NORMAL));
    assert!(!workflow.is_null());
    let result = compiler_workflow_run(workflow, circuit);
    assert!(!result.is_null());

    // A logical-target compile carries no device metadata: numeric
    // accessors return 0, handle accessors return NULL, and query
    // functions report absence.
    assert_eq!(compile_result_has_device_metadata(result), 0);
    assert!(compile_result_device_metadata_initial_layout(result).is_null());
    assert!(compile_result_device_metadata_final_layout(result).is_null());
    assert_eq!(compile_result_device_metadata_permutation_len(result), 0);
    assert_eq!(
        compile_result_device_metadata_permutation(
            result,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0
        ),
        0
    );
    // A positive length with no metadata is a mismatch.
    let mut original: u32 = 0;
    let mut rewritten: u32 = 0;
    assert_eq!(
        compile_result_device_metadata_permutation(result, &mut original, &mut rewritten, 1),
        -8
    );

    compile_result_free(result);
    compiler_workflow_free(workflow);
    circuit_free(circuit);
}

#[test]
fn test_device_metadata_accessors_null_result() {
    assert_eq!(compile_result_has_device_metadata(std::ptr::null()), -1);
    assert!(compile_result_device_metadata_initial_layout(std::ptr::null()).is_null());
    assert!(compile_result_device_metadata_final_layout(std::ptr::null()).is_null());
    assert_eq!(
        compile_result_device_metadata_permutation_len(std::ptr::null()),
        0
    );
    assert_eq!(
        compile_result_device_metadata_permutation(
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0
        ),
        -1
    );
}

#[test]
fn test_device_metadata_layouts_present_after_device_compile() {
    use binding_c::device::{
        device_bidirectional_line, device_free, device_with_native_gates, layout_num_logical,
    };

    let circuit = build_bell_circuit();
    let device = device_bidirectional_line(c"line-2".as_ptr(), 2);
    assert!(!device.is_null());
    // Device-target compilation requires declared native capabilities.
    assert_eq!(device_with_native_gates(device, c"H,CX".as_ptr()), 0);

    let result = compile_with_device(circuit, COMPILE_MODE_NORMAL, device, std::ptr::null(), 7);
    assert!(!result.is_null());

    // A device-target compile records metadata for every accessor.
    assert_eq!(compile_result_has_device_metadata(result), 1);

    let initial = compile_result_device_metadata_initial_layout(result);
    assert!(!initial.is_null());
    assert_eq!(layout_num_logical(initial), 2);

    let final_layout = compile_result_device_metadata_final_layout(result);
    assert!(!final_layout.is_null());

    // The permutation is reported with the two-step array protocol.
    let len = compile_result_device_metadata_permutation_len(result);
    assert_eq!(len, 2);
    let mut original = [0u32; 2];
    let mut rewritten = [0u32; 2];
    assert_eq!(
        compile_result_device_metadata_permutation(
            result,
            original.as_mut_ptr(),
            rewritten.as_mut_ptr(),
            len
        ),
        0
    );
    for i in 0..len {
        assert!(
            original[i] < 2 && rewritten[i] < 2,
            "permutation ids must be in range"
        );
    }

    // Length mismatch is rejected.
    assert_eq!(
        compile_result_device_metadata_permutation(
            result,
            original.as_mut_ptr(),
            rewritten.as_mut_ptr(),
            len + 1
        ),
        -8
    );
    assert_eq!(
        compile_result_device_metadata_permutation(
            result,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            len
        ),
        -1
    );

    layout_free(initial);
    layout_free(final_layout);
    compile_result_free(result);
    device_free(device);
    circuit_free(circuit);
}

#[test]
fn test_compile_basis_topology_basis_policy_and_target_wiring() {
    use binding_c::circuit::{
        CCircuit, circuit_index, circuit_multi_control, circuit_num_operations, circuit_to_matrix,
        circuit_to_matrix_len, circuit_unitary, value_operation_free, value_operation_name,
    };
    use binding_c::device::{device_bidirectional_line, device_free, device_with_native_gates};
    use binding_c::error::{CqlibStatus, cqlib_string_free};
    use num_complex::Complex64;
    use std::ffi::{CStr, CString};
    use std::ptr;

    let cstr = |s: &str| CString::new(s).unwrap();
    let c_matrix = |circuit: *const CCircuit| -> Vec<Complex64> {
        let complex_len = circuit_to_matrix_len(circuit, ptr::null(), 0);
        assert!(complex_len > 0);
        let f64_len = complex_len * 2;
        let mut raw = vec![0.0f64; f64_len];
        assert_eq!(
            circuit_to_matrix(circuit, ptr::null(), 0, raw.as_mut_ptr(), f64_len),
            complex_len
        );
        raw.chunks_exact(2)
            .map(|pair| Complex64::new(pair[0], pair[1]))
            .collect()
    };
    let assert_close = |a: &[Complex64], b: &[Complex64]| {
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((*x - *y).norm() < 1e-9, "mismatch: {x} vs {y}");
        }
    };

    // 1. Basis compilation & workflow: CX -> H, CZ, H.
    let c_cx = circuit_new(2);
    assert_eq!(circuit_cx(c_cx, 0, 1), 0);
    let h_name = cstr("H");
    let cz_name = cstr("CZ");
    let basis = [h_name.as_ptr(), cz_name.as_ptr()];

    let res = compile_with_basis(c_cx, COMPILE_MODE_NORMAL, basis.as_ptr(), 2, ptr::null());
    assert!(!res.is_null());
    assert_eq!(compile_result_has_device_metadata(res), 0);
    let out_c = compile_result_circuit(res);
    assert_close(&c_matrix(out_c), &c_matrix(c_cx));
    assert_eq!(circuit_num_operations(out_c), 3);
    circuit_free(out_c);
    compile_result_free(res);

    let wf = compiler_workflow_new_with_basis(COMPILE_MODE_NORMAL, basis.as_ptr(), 2, ptr::null());
    assert!(!wf.is_null());
    let wf_res = compiler_workflow_run(wf, c_cx);
    assert!(!wf_res.is_null());
    let wf_out = compile_result_circuit(wf_res);
    assert_close(&c_matrix(wf_out), &c_matrix(c_cx));
    circuit_free(wf_out);
    compile_result_free(wf_res);
    compiler_workflow_free(wf);

    // 2. TopologyBasis compilation & workflow: device native = {CX}, explicit basis = {H, CZ}.
    let dev_name = cstr("line-2");
    let cx_name = cstr("CX");
    let dev = device_bidirectional_line(dev_name.as_ptr(), 2);
    assert!(!dev.is_null());
    assert_eq!(device_with_native_gates(dev, cx_name.as_ptr()), 0);

    let tb_res = compile_with_topology_basis(
        c_cx,
        COMPILE_MODE_NORMAL,
        dev,
        ptr::null(),
        7,
        basis.as_ptr(),
        2,
        ptr::null(),
    );
    assert!(!tb_res.is_null());
    assert_eq!(compile_result_has_device_metadata(tb_res), 1);
    let tb_out = compile_result_circuit(tb_res);
    assert_close(&c_matrix(tb_out), &c_matrix(c_cx));
    assert_eq!(circuit_num_operations(tb_out), 3);
    circuit_free(tb_out);
    compile_result_free(tb_res);

    let tb_wf = compiler_workflow_new_with_topology_basis(
        COMPILE_MODE_NORMAL,
        dev,
        ptr::null(),
        7,
        basis.as_ptr(),
        2,
        ptr::null(),
    );
    assert!(!tb_wf.is_null());
    let tb_wf_res = compiler_workflow_run(tb_wf, c_cx);
    assert!(!tb_wf_res.is_null());
    compile_result_free(tb_wf_res);
    compiler_workflow_free(tb_wf);

    let dev_wf =
        compiler_workflow_new_with_device(COMPILE_MODE_NORMAL, dev, ptr::null(), 7, ptr::null());
    assert!(!dev_wf.is_null());
    let dev_wf_res = compiler_workflow_run(dev_wf, c_cx);
    assert!(!dev_wf_res.is_null());
    assert_eq!(compile_result_has_device_metadata(dev_wf_res), 1);
    compile_result_free(dev_wf_res);
    compiler_workflow_free(dev_wf);
    device_free(dev);
    circuit_free(c_cx);

    // 3. CResourcePolicy wiring: 4-qubit MCX allocates 1 clean ancilla when allowed.
    let c_mcx = circuit_new(4);
    let x_name = cstr("X");
    let ctrls = [0u32, 1u32, 2u32];
    let tgts = [3u32];
    assert_eq!(
        circuit_multi_control(
            c_mcx,
            x_name.as_ptr(),
            ctrls.as_ptr(),
            3,
            tgts.as_ptr(),
            1,
            ptr::null(),
            0
        ),
        0
    );
    let default_res = compile_with_policy(c_mcx, logical_config(COMPILE_MODE_NORMAL), ptr::null());
    assert!(!default_res.is_null());
    let default_c = compile_result_circuit(default_res);
    assert_eq!(circuit_num_qubits(default_c), 4);
    circuit_free(default_c);
    compile_result_free(default_res);

    let mut policy = resource_policy_default();
    policy.max_pre_layout_clean_ancillas = 1;
    let clean_res = compile_with_policy(c_mcx, logical_config(COMPILE_MODE_NORMAL), &policy);
    assert!(!clean_res.is_null());
    let clean_c = compile_result_circuit(clean_res);
    assert_eq!(circuit_num_qubits(clean_c), 5);
    circuit_free(clean_c);
    compile_result_free(clean_res);

    // Same clean-ancilla policy via reusable workflow (`compiler_workflow_new_with_policy`).
    let clean_wf = compiler_workflow_new_with_policy(logical_config(COMPILE_MODE_NORMAL), &policy);
    assert!(!clean_wf.is_null());
    let clean_wf_res = compiler_workflow_run(clean_wf, c_mcx);
    assert!(!clean_wf_res.is_null());
    let clean_wf_c = compile_result_circuit(clean_wf_res);
    assert_eq!(circuit_num_qubits(clean_wf_c), 5);
    circuit_free(clean_wf_c);
    compile_result_free(clean_wf_res);
    compiler_workflow_free(clean_wf);

    // `compile_with_device_and_policy` with explicit policy.
    let dev5_name = cstr("line-5");
    let dev5 = device_bidirectional_line(dev5_name.as_ptr(), 5);
    let dev5_gates = cstr("H,T,TDG,CX");
    assert_eq!(device_with_native_gates(dev5, dev5_gates.as_ptr()), 0);
    let dev_pol_res =
        compile_with_device_and_policy(c_mcx, COMPILE_MODE_NORMAL, dev5, ptr::null(), 11, &policy);
    assert!(!dev_pol_res.is_null());
    assert_eq!(compile_result_has_device_metadata(dev_pol_res), 1);
    compile_result_free(dev_pol_res);
    device_free(dev5);
    circuit_free(c_mcx);

    // 4. CDecomposeUnitaryTarget wired into decompose_unitaries & resynthesize_two_qubit_blocks.
    let u_name = cstr("U");
    let n1q = [u_name.as_ptr()];
    let n2q = [cz_name.as_ptr()];
    let cz_target =
        decompose_unitary_target_from_standard_gates(n1q.as_ptr(), 1, n2q.as_ptr(), 1, 0);
    assert!(!cz_target.is_null());

    let swap_mat = [
        Complex64::new(1.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(1.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(1.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(0.0, 0.0),
        Complex64::new(1.0, 0.0),
    ];
    let c_swap = circuit_new(2);
    let q01 = [0u32, 1u32];
    let swap_lbl = cstr("SWAP_U");
    assert_eq!(
        circuit_unitary(
            c_swap,
            swap_lbl.as_ptr(),
            2,
            swap_mat.as_ptr(),
            q01.as_ptr(),
            2
        ),
        0
    );
    let mut stats = CDecompositionRuleStats {
        hits: 0,
        misses: 0,
        inserts: 0,
    };
    let dec = decompose_unitaries_with_rule_stats_and_target(
        c_swap,
        decompose_unitary_config_default(),
        &mut stats,
        cz_target,
    );
    assert!(!dec.is_null());
    assert_close(&c_matrix(dec), &c_matrix(c_swap));
    let mut cz_count = 0usize;
    for i in 0..circuit_num_operations(dec) {
        let op = circuit_index(dec, i);
        let name_ptr = value_operation_name(op);
        let name = unsafe { CStr::from_ptr(name_ptr) }
            .to_str()
            .unwrap()
            .to_string();
        cqlib_string_free(name_ptr);
        value_operation_free(op);
        assert_ne!(name, "CX");
        if name == "CZ" {
            cz_count += 1;
        }
    }
    assert_eq!(cz_count, 3);
    circuit_free(dec);
    circuit_free(c_swap);

    let c_3cx = circuit_new(2);
    assert_eq!(circuit_cx(c_3cx, 0, 1), 0);
    assert_eq!(circuit_cx(c_3cx, 0, 1), 0);
    assert_eq!(circuit_cx(c_3cx, 0, 1), 0);
    let resyn =
        resynthesize_two_qubit_blocks_with_target(c_3cx, resynthesis_config_normal(), cz_target);
    assert!(!resyn.is_null());
    assert_close(&c_matrix(resyn), &c_matrix(c_3cx));
    let mut resyn_cz = 0usize;
    for i in 0..circuit_num_operations(resyn) {
        let op = circuit_index(resyn, i);
        let name_ptr = value_operation_name(op);
        let name = unsafe { CStr::from_ptr(name_ptr) }
            .to_str()
            .unwrap()
            .to_string();
        cqlib_string_free(name_ptr);
        value_operation_free(op);
        assert_ne!(name, "CX");
        if name == "CZ" {
            resyn_cz += 1;
        }
    }
    assert_eq!(resyn_cz, 1);
    circuit_free(resyn);
    circuit_free(c_3cx);

    // 5. Length-checked cost API rejects short/extra qubit_ids_len and misaligned out before reading/writing.
    let op_names = [cx_name.as_ptr()];
    let qids = [0u32, 1u32];
    let qcounts = [2u32];
    let mut cost = CTargetBasisCost {
        two_qubit_ops: 99,
        depth: 99,
        total_ops: 99,
        parameterized_ops: 99,
    };
    assert_eq!(
        decompose_unitary_target_cost_of_fixed_operations_with_len(
            cz_target,
            ptr::null(),
            ptr::null(),
            1, // non-zero qubit_ids_len with num_ops == 0
            ptr::null(),
            0,
            &mut cost,
        ),
        CqlibStatus::InvalidParam as i32
    );
    let misaligned_out = std::ptr::without_provenance_mut::<CTargetBasisCost>(1);
    assert_eq!(
        decompose_unitary_target_cost_of_fixed_operations_with_len(
            cz_target,
            op_names.as_ptr(),
            qids.as_ptr(),
            2,
            qcounts.as_ptr(),
            1,
            misaligned_out,
        ),
        CqlibStatus::InvalidParam as i32
    );
    assert_eq!(
        decompose_unitary_target_cost_of_fixed_operations_with_len(
            cz_target,
            op_names.as_ptr(),
            qids.as_ptr(),
            1,
            qcounts.as_ptr(),
            1,
            &mut cost,
        ),
        CqlibStatus::InvalidParam as i32
    );
    assert_eq!(cost.two_qubit_ops, 99);
    assert_eq!(
        decompose_unitary_target_cost_of_fixed_operations_with_len(
            cz_target,
            op_names.as_ptr(),
            qids.as_ptr(),
            2,
            qcounts.as_ptr(),
            1,
            &mut cost,
        ),
        0
    );
    assert_eq!(cost.two_qubit_ops, 1);
    decompose_unitary_target_free(cz_target);
}
