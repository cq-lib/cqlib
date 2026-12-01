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
#include <stdint.h>
#include <stdio.h>
#include <string.h>

/* Verify header double-inclusion idempotence. */
/* clang-format off */
#include "cqlib_c.h"
#include "cqlib_c.h"
/* clang-format on */

static void test_version_and_status_constants(void) {
    assert(CQLIB_ABI_VERSION == 1u);
    assert(cqlib_abi_version() == CQLIB_ABI_VERSION);

    const char* ver = cqlib_version_string();
    assert(ver != NULL);
    char prefix[64];
    int n = snprintf(prefix, sizeof(prefix), "%u.%u.%u", (unsigned)CQLIB_VERSION_MAJOR,
                     (unsigned)CQLIB_VERSION_MINOR, (unsigned)CQLIB_VERSION_PATCH);
    assert(n > 0);
    assert(strncmp(ver, prefix, (size_t)n) == 0);

    assert(CQLIB_STATUS_OK == 0);
    assert(CQLIB_STATUS_NULL_PTR == -1);
    assert(CQLIB_STATUS_QUBIT_OUT_OF_BOUNDS == -2);
    assert(CQLIB_STATUS_CIRCUIT_ERROR == -3);
    assert(CQLIB_STATUS_PARSE_ERROR == -4);
    assert(CQLIB_STATUS_IO_ERROR == -5);
    assert(CQLIB_STATUS_COMPILER_ERROR == -6);
    assert(CQLIB_STATUS_SIMULATION_ERROR == -7);
    assert(CQLIB_STATUS_INVALID_PARAM == -8);

    assert(strcmp(cqlib_status_string(CQLIB_STATUS_OK), "ok") == 0);
    assert(strcmp(cqlib_status_string(CQLIB_STATUS_NULL_PTR), "null pointer") == 0);
    assert(strcmp(cqlib_status_string(CQLIB_STATUS_INVALID_PARAM), "invalid parameter") == 0);
    assert(strcmp(cqlib_status_string(-999), "unknown status") == 0);
}

static void test_last_error_lifecycle(void) {
    cqlib_clear_error();
    assert(cqlib_last_error_code() == CQLIB_STATUS_OK);
    assert(cqlib_last_error_message() == NULL);

    /* Trigger an error that records TLS diagnostics: compile() rejects non-Logical. */
    CCircuit* circuit = circuit_new(1);
    assert(circuit != NULL);
    assert(circuit_h(circuit, 0) == 0);

    CompileConfigC bad_cfg;
    memset(&bad_cfg, 0, sizeof(bad_cfg));
    bad_cfg.mode = COMPILE_MODE_NORMAL;
    bad_cfg.target = COMPILE_TARGET_BASIS;
    assert(compile(circuit, bad_cfg) == NULL);
    assert(cqlib_last_error_code() == CQLIB_STATUS_INVALID_PARAM);
    const char* msg = cqlib_last_error_message();
    assert(msg != NULL && strlen(msg) > 0);

    /* POSIX errno semantics: a subsequent successful call does NOT clear last error. */
    CompileConfigC ok_cfg;
    memset(&ok_cfg, 0, sizeof(ok_cfg));
    ok_cfg.mode = COMPILE_MODE_NORMAL;
    ok_cfg.target = COMPILE_TARGET_LOGICAL;
    CCompileResult* res = compile(circuit, ok_cfg);
    assert(res != NULL);
    assert(cqlib_last_error_code() == CQLIB_STATUS_INVALID_PARAM);
    assert(cqlib_last_error_message() != NULL);

    /* Out-of-bounds compile_result_step_changed returns -8 (InvalidParam). */
    uintptr_t steps = compile_result_num_steps(res);
    assert(compile_result_step_changed(res, steps + 10) == CQLIB_STATUS_INVALID_PARAM);
    assert(compile_result_step_changed(NULL, 0) == CQLIB_STATUS_NULL_PTR);
    compile_result_free(res);

    /* Explicit clear resets code and message. */
    cqlib_clear_error();
    assert(cqlib_last_error_code() == CQLIB_STATUS_OK);
    assert(cqlib_last_error_message() == NULL);

    circuit_free(circuit);
}

static void test_commit1_boundary_semantics(void) {
    /* param_evaluate returns NaN on NULL, invalid bindings, or unbound symbol. */
    assert(isnan(param_evaluate(NULL, NULL)));
    CParameter* theta = param_symbol("theta");
    assert(theta != NULL);
    assert(isnan(param_evaluate(theta, NULL)));
    assert(fabs(param_evaluate(theta, "theta:1.5") - 1.5) < 1e-12);
    param_free(theta);
    CParameter* cval = param_from_double(1.5);
    assert(cval != NULL);
    assert(fabs(param_evaluate(cval, NULL) - 1.5) < 1e-12);
    assert(isnan(param_evaluate(cval, "bad_binding_without_colon")));
    param_free(cval);

    /* execution_result_from_counts rejects width mismatch and count overflow. */
    const char* bad_bits[1] = {"0"};
    const uint64_t ok_counts[1] = {10};
    assert(execution_result_from_counts("t1", 2, 10, bad_bits, ok_counts, 1) == NULL);

    const char* overflow_bits[2] = {"00", "11"};
    const uint64_t overflow_counts[2] = {UINT64_MAX, 1};
    assert(execution_result_from_counts("t2", 2, 10, overflow_bits, overflow_counts, 2) == NULL);

    /* Checkpoint bound to circuit: cross-circuit commit/rollback returns -3 and
     * does NOT consume the checkpoint token. */
    CCircuit* c1 = circuit_new(1);
    CCircuit* c2 = circuit_new(1);
    assert(c1 != NULL && c2 != NULL);
    CCheckpoint* cp = circuit_checkpoint(c1);
    assert(cp != NULL);
    assert(circuit_h(c1, 0) == 0);
    assert(circuit_commit(c2, cp) == CQLIB_STATUS_CIRCUIT_ERROR);
    assert(circuit_rollback_to(c2, cp) == CQLIB_STATUS_CIRCUIT_ERROR);
    assert(circuit_rollback_to(c1, cp) == CQLIB_STATUS_OK);
    assert(circuit_num_operations(c1) == 0);
    circuit_free(c2);
    circuit_free(c1);
}

int main(void) {
    test_version_and_status_constants();
    test_last_error_lifecycle();
    test_commit1_boundary_semantics();
    printf("binding-c error/version tests passed\n");
    return 0;
}
