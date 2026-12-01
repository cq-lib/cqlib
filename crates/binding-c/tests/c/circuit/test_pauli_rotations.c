/*
 * C11 consumer test for all 9 canonical two-qubit Pauli rotation gates
 * across Circuit (numeric + symbolic) and QIS simulators.
 */

#include <assert.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "cqlib_c.h"

int main(void) {
    CCircuit* qc = circuit_new(2);
    assert(qc != NULL);

    assert(circuit_pauli_rxx(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_rxy(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_rxz(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_ryx(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_ryy(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_ryz(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_rzx(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_rzy(qc, 0, 1, 0.25) == 0);
    assert(circuit_pauli_rzz(qc, 0, 1, 0.25) == 0);

    CParameter* theta = param_parse("theta");
    assert(theta != NULL);
    assert(circuit_pauli_rxx_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_rxy_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_rxz_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_ryx_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_ryy_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_ryz_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_rzx_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_rzy_param(qc, 0, 1, theta) == 0);
    assert(circuit_pauli_rzz_param(qc, 0, 1, theta) == 0);
    assert(circuit_num_operations(qc) == 18);

    param_free(theta);
    circuit_free(qc);

    CStatevector* sv = statevector_new(2);
    CDensityMatrix* dm = density_matrix_new(2);
    CDensityMatrixNoise* dmn = density_matrix_noise_new(2, NULL);
    assert(sv != NULL && dm != NULL && dmn != NULL);

    assert(statevector_apply_pauli_rxx(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_rxy(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_rxz(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_ryx(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_ryy(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_ryz(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_rzx(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_rzy(sv, 0, 1, 0.2) == 0);
    assert(statevector_apply_pauli_rzz(sv, 0, 1, 0.2) == 0);

    assert(density_matrix_apply_pauli_rxx(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_rxy(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_rxz(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_ryx(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_ryy(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_ryz(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_rzx(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_rzy(dm, 0, 1, 0.2) == 0);
    assert(density_matrix_apply_pauli_rzz(dm, 0, 1, 0.2) == 0);

    assert(density_matrix_noise_apply_pauli_rxx(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_rxy(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_rxz(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_ryx(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_ryy(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_ryz(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_rzx(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_rzy(dmn, 0, 1, 0.2) == 0);
    assert(density_matrix_noise_apply_pauli_rzz(dmn, 0, 1, 0.2) == 0);

    double sv_p[4], dm_p[4], dmn_p[4];
    assert(statevector_probabilities(sv, sv_p, 4) == 0);
    assert(density_matrix_probabilities(dm, dm_p, 4) == 0);
    assert(density_matrix_noise_probabilities(dmn, dmn_p, 4) == 0);
    for (int i = 0; i < 4; ++i) {
        assert(fabs(sv_p[i] - dm_p[i]) < 1e-12);
        assert(fabs(sv_p[i] - dmn_p[i]) < 1e-12);
    }

    statevector_free(sv);
    density_matrix_free(dm);
    density_matrix_noise_free(dmn);

    /* operation_new / operation_name check */
    uint32_t qs[2] = {0, 1};
    double ps[1] = {0.5};
    COperation* op = operation_new("PauliRXY", qs, 2, ps, 1);
    assert(op != NULL);
    char* name = operation_name(op);
    assert(name != NULL && strcmp(name, "PauliRXY") == 0);
    cqlib_string_free(name);
    operation_free(op);

    return 0;
}
