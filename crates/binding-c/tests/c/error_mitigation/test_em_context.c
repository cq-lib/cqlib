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

#include "cqlib_c.h"

typedef struct EstimatorCtx {
    int calls;
    int fail_on_call;
    int fail_code;
    int return_nan;
    int return_inf_var;
} EstimatorCtx;

static int32_t zne_ctx_estimator(const CCircuit* circuit, const CHamiltonian* hamiltonian,
                                 uintptr_t shots, double* expectation, double* variance,
                                 void* user_data) {
    (void)hamiltonian;
    (void)shots;
    EstimatorCtx* ctx = (EstimatorCtx*)user_data;
    ctx->calls += 1;
    if (ctx->fail_on_call > 0 && ctx->calls == ctx->fail_on_call) {
        return ctx->fail_code;
    }
    if (ctx->return_nan) {
        *expectation = NAN;
        *variance = 0.0;
        return 0;
    }
    if (ctx->return_inf_var) {
        *expectation = 1.0;
        *variance = INFINITY;
        return 0;
    }
    *expectation = (double)circuit_num_operations(circuit);
    *variance = 0.0;
    return 0;
}

static int32_t vd_ctx_estimator(const CCircuit* circuit, const CHamiltonian* hamiltonian,
                                uintptr_t shots, double* expectation, double* variance,
                                void* user_data) {
    (void)circuit;
    (void)shots;
    EstimatorCtx* ctx = (EstimatorCtx*)user_data;
    ctx->calls += 1;
    if (ctx->fail_on_call > 0 && ctx->calls == ctx->fail_on_call) {
        return ctx->fail_code;
    }
    assert(hamiltonian != NULL);
    CPauliString* term = NULL;
    Complex64 coeff = {0.0, 0.0};
    assert(hamiltonian_get_term(hamiltonian, 0, &term, &coeff) == 0);
    int32_t q0 = pauli_string_get_pauli(term, 0);
    pauli_string_free(term);

    if (q0 == PAULI_Z) {
        *expectation = 4.0;
        *variance = 0.1;
    } else {
        *expectation = 2.0;
        *variance = 0.05;
    }
    return 0;
}

static void test_zne_with_context(void) {
    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);
    assert(circuit_h(qc, 0) == 0);
    assert(circuit_cx(qc, 0, 1) == 0);

    const int32_t levels[3] = {0, 1, 2};
    CZneMitigation* zne = zne_mitigation_new(qc, levels, 3);
    assert(zne != NULL);

    CPauliString* zz = pauli_string_parse("ZZ");
    CHamiltonian* ham = hamiltonian_from_pauli(zz);
    assert(ham != NULL);

    /* NULL callback must return -1. */
    double buf[3] = {-99.0, -99.0, -99.0};
    assert(zne_run_em_sequence_with_context(zne, NULL, ham, NULL, NULL, buf, 3) ==
           CQLIB_STATUS_NULL_PTR);

    /* Short-circuit on 2nd call with custom error code -42; sentinel buffer untouched. */
    EstimatorCtx fail_ctx = {0, 2, -42, 0, 0};
    assert(zne_run_em_sequence_with_context(zne, NULL, ham, zne_ctx_estimator, &fail_ctx, buf, 3) ==
           -42);
    assert(fail_ctx.calls == 2);
    assert(buf[0] == -99.0 && buf[1] == -99.0 && buf[2] == -99.0);

    /* Reject non-finite expectation and infinite variance. */
    EstimatorCtx nan_ctx = {0, 0, 0, 1, 0};
    assert(zne_run_em_sequence_with_context(zne, NULL, ham, zne_ctx_estimator, &nan_ctx, buf, 3) ==
           CQLIB_STATUS_SIMULATION_ERROR);
    EstimatorCtx inf_ctx = {0, 0, 0, 0, 1};
    assert(zne_run_em_sequence_with_shots_with_context(zne, NULL, ham, 100, zne_ctx_estimator,
                                                       &inf_ctx, buf,
                                                       3) == CQLIB_STATUS_SIMULATION_ERROR);

    /* Success path for both ZNE context entry points. */
    EstimatorCtx ok_ctx = {0, 0, 0, 0, 0};
    assert(zne_run_em_sequence_with_shots_with_context(zne, NULL, ham, 256, zne_ctx_estimator,
                                                       &ok_ctx, buf, 3) == 0);
    assert(ok_ctx.calls == 3);
    assert(buf[0] == 2.0 && buf[1] == 6.0 && buf[2] == 10.0);

    hamiltonian_free(ham);
    zne_mitigation_free(zne);
    circuit_free(qc);
}

static void test_vd_with_context(void) {
    CCircuit* qc = circuit_new(1);
    assert(qc != NULL);
    assert(circuit_h(qc, 0) == 0);

    CVirtualDistillation* vd = virtual_distillation_new(qc, 2);
    assert(vd != NULL);
    CPauliString* z = pauli_string_parse("Z");
    CHamiltonian* ham = hamiltonian_from_pauli(z);
    assert(ham != NULL);

    double mean = -77.0;
    double var = -88.0;

    /* Numerator & denominator separate context entry points. */
    EstimatorCtx ctx = {0, 0, 0, 0, 0};
    assert(virtual_distillation_run_numerator_circuit_with_context(vd, ham, 100, vd_ctx_estimator,
                                                                   &ctx, &mean, &var) == 0);
    assert(fabs(mean - 4.0) < 1e-12 && fabs(var - 0.1) < 1e-12);

    assert(virtual_distillation_run_denominator_circuit_with_context(vd, 100, vd_ctx_estimator,
                                                                     &ctx, &mean, &var) == 0);
    assert(fabs(mean - 2.0) < 1e-12 && fabs(var - 0.05) < 1e-12);

    /* Combined run_vd_with_context: failure leaves sentinels untouched, then retry succeeds. */
    mean = -77.0;
    var = -88.0;
    EstimatorCtx fail_ctx = {0, 2, -55, 0, 0};
    assert(virtual_distillation_run_vd_with_context(vd, ham, 100, 100, vd_ctx_estimator, &fail_ctx,
                                                    &mean, &var) == -55);
    assert(fail_ctx.calls == 2);
    assert(mean == -77.0 && var == -88.0);

    EstimatorCtx ok_ctx = {0, 0, 0, 0, 0};
    assert(virtual_distillation_run_vd_with_context(vd, ham, 100, 100, vd_ctx_estimator, &ok_ctx,
                                                    &mean, &var) == 0);
    assert(fabs(mean - 2.0) < 1e-12 && fabs(var - 0.075) < 1e-12);

    hamiltonian_free(ham);
    virtual_distillation_free(vd);
    circuit_free(qc);
}

static void test_unified_rollback_and_retry(void) {
    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);
    assert(circuit_h(qc, 0) == 0);
    assert(circuit_cx(qc, 0, 1) == 0);

    const int32_t levels[3] = {0, 1, 2};
    CErrorMitigation* em = error_mitigation_new(qc, MITIGATION_ZNE, levels, 3, 0);
    assert(em != NULL);
    CPauliString* zz = pauli_string_parse("ZZ");
    CHamiltonian* ham = hamiltonian_from_pauli(zz);
    assert(ham != NULL);

    /* Failing callback rolls back pipeline state; get_mitigated still reports not-run error. */
    EstimatorCtx fail_ctx = {0, 2, -33, 0, 0};
    assert(error_mitigation_run_with_context(em, MITIGATION_ZNE, ham, 0, 0, zne_ctx_estimator,
                                             &fail_ctx) == -33);
    assert(fail_ctx.calls == 2);

    double exp_val = -123.0;
    double var_val = -456.0;
    assert(error_mitigation_get_mitigated(em, PROCESS_ZNE_POLYNOMIAL, 1, &exp_val, &var_val) ==
           CQLIB_STATUS_SIMULATION_ERROR);
    assert(exp_val == -123.0 && var_val == -456.0);

    /* Retrying on the same handle succeeds cleanly. */
    EstimatorCtx ok_ctx = {0, 0, 0, 0, 0};
    assert(error_mitigation_run_with_context(em, MITIGATION_ZNE, ham, 0, 0, zne_ctx_estimator,
                                             &ok_ctx) == 0);
    assert(ok_ctx.calls == 3);
    assert(error_mitigation_get_mitigated(em, PROCESS_ZNE_POLYNOMIAL, 1, &exp_val, &var_val) == 0);
    assert(isfinite(exp_val));

    hamiltonian_free(ham);
    error_mitigation_free(em);
    circuit_free(qc);
}

int main(void) {
    test_zne_with_context();
    test_vd_with_context();
    test_unified_rollback_and_retry();
    printf("binding-c error mitigation context tests passed\n");
    return 0;
}
