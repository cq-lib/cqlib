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

#include <assert.h>
#include <stdio.h>
#include <string.h>

#include "cqlib_c.h"

static void test_compile_with_basis_and_workflow(void) {
    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);
    assert(circuit_h(qc, 0) == 0);
    assert(circuit_cx(qc, 0, 1) == 0);

    const char* basis[3] = {"RZ", "RX", "CZ"};
    CResourcePolicy policy = resource_policy_default();

    CCompileResult* res = compile_with_basis(qc, COMPILE_MODE_NORMAL, basis, 3, &policy);
    assert(res != NULL);
    CCircuit* compiled = compile_result_circuit(res);
    assert(compiled != NULL);
    /* Verify lowered circuit only uses gates from the requested basis. */
    uintptr_t nops = circuit_num_operations(compiled);
    assert(nops > 0);
    for (uintptr_t i = 0; i < nops; ++i) {
        CValueOperation* op = circuit_index(compiled, i);
        assert(op != NULL);
        char* name = value_operation_name(op);
        assert(name != NULL);
        assert(strcmp(name, "RZ") == 0 || strcmp(name, "RX") == 0 || strcmp(name, "CZ") == 0);
        cqlib_string_free(name);
        value_operation_free(op);
    }
    circuit_free(compiled);
    compile_result_free(res);

    /* Reusable basis workflow. */
    CCompilerWorkflow* wf = compiler_workflow_new_with_basis(COMPILE_MODE_NORMAL, basis, 3, NULL);
    assert(wf != NULL);
    CCompileResult* wf_res = compiler_workflow_run(wf, qc);
    assert(wf_res != NULL);
    compile_result_free(wf_res);
    compiler_workflow_free(wf);

    /* Invalid gate name must fail cleanly. */
    const char* bad_basis[1] = {"NO_SUCH_GATE"};
    assert(compile_with_basis(qc, COMPILE_MODE_NORMAL, bad_basis, 1, NULL) == NULL);

    circuit_free(qc);
}

static void test_compile_with_policy_and_device_topology(void) {
    /* Logical compile_with_policy + compiler_workflow_new_with_policy. */
    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);
    assert(circuit_h(qc, 0) == 0);
    assert(circuit_h(qc, 0) == 0);
    assert(circuit_cx(qc, 0, 1) == 0);

    CompileConfigC cfg;
    memset(&cfg, 0, sizeof(cfg));
    cfg.mode = COMPILE_MODE_NORMAL;
    cfg.target = COMPILE_TARGET_LOGICAL;
    CResourcePolicy policy = resource_policy_default();

    CCompileResult* r1 = compile_with_policy(qc, cfg, &policy);
    assert(r1 != NULL);
    compile_result_free(r1);

    CCompilerWorkflow* wf_pol = compiler_workflow_new_with_policy(cfg, &policy);
    assert(wf_pol != NULL);
    CCompileResult* r2 = compiler_workflow_run(wf_pol, qc);
    assert(r2 != NULL);
    compile_result_free(r2);
    compiler_workflow_free(wf_pol);

    /* Non-default policy actually takes effect: 4-control MCX allocates clean ancillas
     * when max_pre_layout_clean_ancillas > 0, and allocates none when set to 0. */
    CCircuit* mcx = circuit_new(5);
    assert(mcx != NULL);
    const uint32_t ctrls[4] = {0, 1, 2, 3};
    const uint32_t targets[1] = {4};
    assert(circuit_multi_control(mcx, "X", ctrls, 4, targets, 1, NULL, 0) == 0);
    CResourcePolicy no_ancilla = resource_policy_default();
    no_ancilla.max_pre_layout_clean_ancillas = 0;
    CResourcePolicy with_ancilla = resource_policy_default();
    with_ancilla.max_pre_layout_clean_ancillas = 2;
    CCompileResult* r_no_ancilla = compile_with_policy(mcx, cfg, &no_ancilla);
    CCompileResult* r_with_ancilla = compile_with_policy(mcx, cfg, &with_ancilla);
    assert(r_no_ancilla != NULL && r_with_ancilla != NULL);
    CCircuit* c_no_ancilla = compile_result_circuit(r_no_ancilla);
    CCircuit* c_with_ancilla = compile_result_circuit(r_with_ancilla);
    assert(c_no_ancilla != NULL && c_with_ancilla != NULL);
    assert(circuit_num_qubits(c_no_ancilla) == 5);
    assert(circuit_num_qubits(c_with_ancilla) > 5);
    circuit_free(c_no_ancilla);
    circuit_free(c_with_ancilla);
    compile_result_free(r_no_ancilla);
    compile_result_free(r_with_ancilla);
    circuit_free(mcx);

    /* Device + topology-basis workflows on a 3-qubit linear device. */
    CDevice* dev = device_bidirectional_line("lin3", 3);
    assert(dev != NULL);
    assert(device_with_native_gates(dev, "H,RZ,RX,CZ") == 0);

    CCompileResult* r_dev =
        compile_with_device_and_policy(qc, COMPILE_MODE_NORMAL, dev, NULL, 42, &policy);
    assert(r_dev != NULL);
    compile_result_free(r_dev);

    CCompilerWorkflow* wf_dev =
        compiler_workflow_new_with_device(COMPILE_MODE_NORMAL, dev, NULL, 42, &policy);
    assert(wf_dev != NULL);
    CCompileResult* r_wf_dev = compiler_workflow_run(wf_dev, qc);
    assert(r_wf_dev != NULL);
    compile_result_free(r_wf_dev);
    compiler_workflow_free(wf_dev);

    const char* topo_basis[3] = {"RZ", "RX", "CX"};
    CCompileResult* r_tb =
        compile_with_topology_basis(qc, COMPILE_MODE_NORMAL, dev, NULL, 42, topo_basis, 3, &policy);
    assert(r_tb != NULL);
    compile_result_free(r_tb);

    CCompilerWorkflow* wf_tb = compiler_workflow_new_with_topology_basis(
        COMPILE_MODE_NORMAL, dev, NULL, 42, topo_basis, 3, &policy);
    assert(wf_tb != NULL);
    CCompileResult* r_wf_tb = compiler_workflow_run(wf_tb, qc);
    assert(r_wf_tb != NULL);
    compile_result_free(r_wf_tb);
    compiler_workflow_free(wf_tb);

    device_free(dev);
    circuit_free(qc);
}

static void test_decompose_and_resynthesize_with_target(void) {
    /* 1-qubit custom unitary decomposed with an explicit target. */
    Complex64 x_mat[4] = {
        {0.0, 0.0},
        {1.0, 0.0},
        {1.0, 0.0},
        {0.0, 0.0},
    };
    CCircuit* qc1 = circuit_new(1);
    assert(qc1 != NULL);
    uint32_t q0[1] = {0};
    assert(circuit_unitary(qc1, "ux", 1, x_mat, q0, 1) == 0);

    const char* target_gates[4] = {"H", "RZ", "RX", "CX"};
    CDecomposeUnitaryTarget* target = decompose_unitary_target_from_instructions(target_gates, 4);
    assert(target != NULL);

    CUnitaryDecomposeConfig dcfg = decompose_unitary_config_default();
    CCircuit* dec = decompose_unitaries_with_target(qc1, dcfg, target);
    assert(dec != NULL);
    assert(circuit_num_operations(dec) > 0);
    circuit_free(dec);
    circuit_free(qc1);

    /* 2-qubit block resynthesis with target. */
    CCircuit* qc2 = circuit_new(2);
    assert(qc2 != NULL);
    assert(circuit_h(qc2, 0) == 0);
    assert(circuit_cx(qc2, 0, 1) == 0);
    assert(circuit_rz(qc2, 1, 0.5) == 0);
    assert(circuit_cx(qc2, 0, 1) == 0);

    CResynthesisConfig rcfg = resynthesis_config_normal();
    CCircuit* resyn = resynthesize_two_qubit_blocks_with_target(qc2, rcfg, target);
    assert(resyn != NULL);
    assert(circuit_num_operations(resyn) > 0);
    circuit_free(resyn);
    circuit_free(qc2);

    /* Checked cost query with explicit qubit_ids_len. */
    const char* ops[2] = {"H", "CX"};
    const uint32_t qids[3] = {0, 0, 1};
    const uint32_t qcounts[2] = {1, 2};
    CTargetBasisCost cost;
    memset(&cost, 0, sizeof(cost));
    assert(decompose_unitary_target_cost_of_fixed_operations_with_len(target, ops, qids, 3, qcounts,
                                                                      2, &cost) == 0);
    assert(cost.two_qubit_ops == 1);
    /* Short qubit_ids_len must fail with -8. */
    assert(decompose_unitary_target_cost_of_fixed_operations_with_len(target, ops, qids, 2, qcounts,
                                                                      2, &cost) == -8);

    decompose_unitary_target_free(target);
}

int main(void) {
    test_compile_with_basis_and_workflow();
    test_compile_with_policy_and_device_topology();
    test_decompose_and_resynthesize_with_target();
    printf("binding-c compile policy/target tests passed\n");
    return 0;
}
