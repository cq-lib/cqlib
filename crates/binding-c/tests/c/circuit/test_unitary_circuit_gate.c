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
#include <math.h>
#include <stdio.h>
#include <string.h>

#include "cqlib_c.h"

static const double kPi = 3.14159265358979323846;

static void test_unitary_gate_numeric_and_control(void) {
    /* Pauli X matrix */
    Complex64 x_mat[4] = {
        {0.0, 0.0},
        {1.0, 0.0},
        {1.0, 0.0},
        {0.0, 0.0},
    };
    CUnitaryGate* u = unitary_gate_new_numeric("my_x", 1, x_mat, 4);
    assert(u != NULL);
    assert(unitary_gate_num_qubits(u) == 1);
    assert(unitary_gate_num_params(u) == 0);
    assert(unitary_gate_has_matrix(u) == 1);
    assert(unitary_gate_has_symbolic_matrix(u) == 0);
    assert(unitary_gate_has_circuit(u) == 0);

    char* label = unitary_gate_label(u);
    assert(label != NULL && strcmp(label, "my_x") == 0);
    cqlib_string_free(label);

    assert(unitary_gate_resolve_matrix_len(u) == 4);
    Complex64 out[4];
    assert(unitary_gate_resolve_matrix(u, NULL, 0, out, 4) == 0);
    assert(fabs(out[0].re) < 1e-12 && fabs(out[1].re - 1.0) < 1e-12);
    assert(fabs(out[2].re - 1.0) < 1e-12 && fabs(out[3].re) < 1e-12);

    /* control(0) must be rejected; control(1) produces a 2-qubit controlled-X. */
    assert(unitary_gate_control(u, 0) == NULL);
    CUnitaryGate* cu = unitary_gate_control(u, 1);
    assert(cu != NULL);
    assert(unitary_gate_num_qubits(cu) == 2);

    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);
    assert(circuit_x(qc, 0) == 0);
    uint32_t qubits[2] = {0, 1};
    assert(circuit_unitary_gate(qc, cu, qubits, 2, NULL, 0) == 0);

    /* Applying controlled-X to |10> yields |11> (index 3 in LSB or MSB: both have P(11)=1). */
    CStatevector* sv = statevector_from_circuit(qc);
    assert(sv != NULL);
    double probs[4] = {0.0};
    assert(statevector_probabilities(sv, probs, 4) == 0);
    assert(fabs(probs[3] - 1.0) < 1e-12);

    statevector_free(sv);
    circuit_free(qc);
    unitary_gate_free(cu);
    unitary_gate_free(u);
    unitary_gate_free(NULL);
}

static void test_unitary_gate_symbolic_and_from_circuit(void) {
    /* Symbolic phase gate diag(1, exp(i * theta)). */
    CParameter* theta = param_symbol("theta");
    assert(theta != NULL);
    CSymbolicComplex* c1 = symbolic_complex_from_complex(1.0, 0.0);
    CSymbolicComplex* c0a = symbolic_complex_from_complex(0.0, 0.0);
    CSymbolicComplex* c0b = symbolic_complex_from_complex(0.0, 0.0);
    CSymbolicComplex* ce = symbolic_complex_exp_i(theta);
    assert(c1 != NULL && c0a != NULL && c0b != NULL && ce != NULL);
    const CSymbolicComplex* elems[4] = {c1, c0a, c0b, ce};
    CSymbolicMatrix* sm = symbolic_matrix_new(2, 2, elems, 4);
    symbolic_complex_free(c1);
    symbolic_complex_free(c0a);
    symbolic_complex_free(c0b);
    symbolic_complex_free(ce);
    param_free(theta);
    assert(sm != NULL);

    const char* names[1] = {"theta"};
    CUnitaryGate* su = unitary_gate_new_symbolic("phase_theta", sm, names, 1);
    symbolic_matrix_free(sm);
    assert(su != NULL);
    assert(unitary_gate_has_symbolic_matrix(su) == 1);
    assert(unitary_gate_num_params(su) == 1);
    assert(unitary_gate_matrix_params_len(su) == 1);

    char* pnames[1] = {NULL};
    assert(unitary_gate_matrix_params(su, pnames, 1) == 1);
    assert(pnames[0] != NULL && strcmp(pnames[0], "theta") == 0);
    cqlib_string_free(pnames[0]);

    double theta_val = kPi / 2.0;
    Complex64 resolved[4];
    assert(unitary_gate_resolve_matrix(su, &theta_val, 1, resolved, 4) == 0);
    assert(fabs(resolved[0].re - 1.0) < 1e-12 && fabs(resolved[0].im) < 1e-12);
    assert(fabs(resolved[3].re) < 1e-12 && fabs(resolved[3].im - 1.0) < 1e-12);
    unitary_gate_free(su);

    /* Circuit-backed CUnitaryGate: independent after freeing source circuit. */
    CCircuit* sub = circuit_new(1);
    assert(sub != NULL);
    assert(circuit_h(sub, 0) == 0);
    CUnitaryGate* from_c = unitary_gate_from_circuit("h_sub", sub);
    circuit_free(sub);
    assert(from_c != NULL);
    assert(unitary_gate_has_circuit(from_c) == 1);
    assert(unitary_gate_resolve_matrix_len(from_c) == 4);
    assert(unitary_gate_resolve_matrix(from_c, NULL, 0, resolved, 4) == 0);
    double inv_sqrt2 = 1.0 / sqrt(2.0);
    assert(fabs(resolved[0].re - inv_sqrt2) < 1e-12);
    assert(fabs(resolved[3].re + inv_sqrt2) < 1e-12);
    unitary_gate_free(from_c);
}

static void test_circuit_gate_completion(void) {
    /* Circuit using only "a", but explicit signature includes unused "b". */
    CCircuit* inner = circuit_new(1);
    assert(inner != NULL);
    CParameter* pa = param_symbol("a");
    assert(pa != NULL);
    assert(circuit_rx_param(inner, 0, pa) == 0);
    param_free(pa);

    const char* sig[2] = {"b", "a"};
    CCircuitGate* cg = circuit_to_gate_with_signature(inner, "rot_sig", sig, 2);
    circuit_free(inner);
    assert(cg != NULL);
    assert(circuit_gate_num_qubits(cg) == 1);
    assert(circuit_gate_num_params(cg) == 2);

    /* circuit_gate_to_circuit returns an independent cloned circuit. */
    CCircuit* extracted = circuit_gate_to_circuit(cg);
    assert(extracted != NULL);
    assert(circuit_num_qubits(extracted) == 1);
    assert(circuit_num_operations(extracted) == 1);
    circuit_free(extracted);

    /* circuit_gate_inverse preserves signature and appends _dg. */
    CCircuitGate* inv = circuit_gate_inverse(cg);
    assert(inv != NULL);
    assert(circuit_gate_num_params(inv) == 2);
    char* inv_name = circuit_gate_name(inv);
    assert(inv_name != NULL && strstr(inv_name, "_dg") != NULL);
    cqlib_string_free(inv_name);
    circuit_gate_free(inv);

    /* circuit_gate_control rejects 0 controls and succeeds for 1 control. */
    assert(circuit_gate_control(cg, 0) == NULL);
    CUnitaryGate* ctrl = circuit_gate_control(cg, 1);
    assert(ctrl != NULL);
    assert(unitary_gate_num_qubits(ctrl) == 2);
    assert(unitary_gate_num_params(ctrl) == 2);
    unitary_gate_free(ctrl);
    circuit_gate_free(cg);
}

int main(void) {
    test_unitary_gate_numeric_and_control();
    test_unitary_gate_symbolic_and_from_circuit();
    test_circuit_gate_completion();
    printf("binding-c unitary & circuit gate tests passed\n");
    return 0;
}
