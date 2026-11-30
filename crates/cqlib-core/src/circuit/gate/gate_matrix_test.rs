// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2025
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
//
// Any modifications or derivative works of this code must retain this
// copyright notice, and modified files need to carry a notice indicating
// that they have been altered from the originals.

use super::*;
use crate::circuit::Parameter;
use crate::circuit::gate::{MCGate, StandardGate};
use crate::circuit::test_utils::assert_is_unitary;
use std::f64::consts::PI;

fn assert_matrix_approx_eq(a: &Array2<Complex<f64>>, b: &Array2<Complex<f64>>) {
    assert_eq!(a.shape(), b.shape(), "Matrix shapes differ");
    for (x, y) in a.iter().zip(b.iter()) {
        let diff = (x - y).norm();
        if diff > f64::EPSILON {
            panic!(
                "Matrices not equal. Diff: {}, Expected: {}, Actual: {}",
                diff, y, x
            );
        }
    }
}

#[test]
fn test_gphase_scalar_matrix() {
    for theta in [0.0, 0.37, -0.51, PI] {
        let matrix = global_phase_gate(theta);
        assert_eq!(matrix.dim(), (1, 1));
        assert!((matrix[[0, 0]] - Complex::from_polar(1.0, theta)).norm() < 1e-12);
        assert_is_unitary(&matrix, 1e-12);
    }
}

#[test]
fn test_gphase_controlled_matrix_matches_metadata_and_inverse() {
    assert_eq!(StandardGate::GPhase.num_qubits(), 0);
    assert_eq!(StandardGate::GPhase.num_ctrl_qubits(), 0);
    assert_eq!(StandardGate::GPhase.num_params(), 1);
    for theta in [0.0, 0.37, -0.51, PI] {
        for controls in 0..=2 {
            let gate = MCGate::new(controls, StandardGate::GPhase);
            assert_eq!(gate.num_qubits(), controls as usize);
            let dim = 1 << gate.num_qubits();
            let matrix = gate.matrix(&[theta]).unwrap();
            let mut expected = Array2::eye(dim);
            expected[[dim - 1, dim - 1]] = Complex::from_polar(1.0, theta);
            crate::circuit::test_utils::assert_matrix_approx_eq(&matrix, &expected, 1e-12);
            assert_is_unitary(&matrix, 1e-12);

            let (inverse, params) = gate.inverse(&[Parameter::from(theta)]).unwrap();
            let inverse_theta = params[0].evaluate(&None).unwrap();
            let inverse_matrix = inverse.matrix(&[inverse_theta]).unwrap();
            let expected_inverse = expected.t().mapv(|value| value.conj());
            crate::circuit::test_utils::assert_matrix_approx_eq(
                &inverse_matrix,
                &expected_inverse,
                1e-12,
            );
        }
    }
}

#[test]
fn test_fixed_gates_unitary() {
    // Batch verify unitarity for all fixed gates
    let gates = vec![
        (&*H_GATE, "H"),
        (&*I_GATE, "I"),
        (&*X_GATE, "X"),
        (&*Y_GATE, "Y"),
        (&*Z_GATE, "Z"),
        (&*S_GATE, "S"),
        (&*SDG_GATE, "SDG"),
        (&*T_GATE, "T"),
        (&*TDG_GATE, "TDG"),
        (&*SWAP_GATE, "SWAP"),
        (&*ISWAP_GATE, "ISWAP"),
        (&*CX_GATE, "CX"),
        (&*CY_GATE, "CY"),
        (&*CZ_GATE, "CZ"),
        (&*CCX_GATE, "CCX"),
        (&*X2P_GATE, "X2P"),
        (&*X2M_GATE, "X2M"),
        (&*Y2P_GATE, "Y2P"),
        (&*Y2M_GATE, "Y2M"),
    ];

    for (gate, _) in gates {
        assert_is_unitary(gate, 1e-10);
    }
}

#[test]
fn test_parameterized_gates_unitary() {
    // Verify unitarity for parameterized gates with random angles
    let thetas = vec![0.0, PI / 2.0, PI, 2.0 * PI, -0.5, 1.234];

    for &theta in &thetas {
        assert_is_unitary(&rx_gate(theta), 1e-10);
        assert_is_unitary(&ry_gate(theta), 1e-10);
        assert_is_unitary(&rz_gate(theta), 1e-10);
        assert_is_unitary(&phase_gate(theta), 1e-10);
        assert_is_unitary(&global_phase_gate(theta), 1e-10);
        assert_is_unitary(&u_gate(theta, 0.5, -0.5), 1e-10);

        // Two-qubit parameterized gates
        assert_is_unitary(&pauli_rxx_gate(theta), 1e-10);
        assert_is_unitary(&pauli_ryy_gate(theta), 1e-10);
        assert_is_unitary(&pauli_rzz_gate(theta), 1e-10);
        assert_is_unitary(&pauli_rzx_gate(theta), 1e-10);
        assert_is_unitary(&rxy_gate(theta, 0.5), 1e-10);
        assert_is_unitary(&crx_gate(theta), 1e-10);
        assert_is_unitary(&cry_gate(theta), 1e-10);
        assert_is_unitary(&crz_gate(theta), 1e-10);
        assert_is_unitary(&xy_gate(theta), 1e-10);
        assert_is_unitary(&xy2p_gate(theta), 1e-10);
        assert_is_unitary(&xy2m_gate(theta), 1e-10);

        // fSim
        assert_is_unitary(&fsim_gate(theta, theta / 2.0), 1e-10);
    }
}

#[test]
fn test_specific_physics_identities() {
    // 1. H * H = I
    let hh = H_GATE.dot(&*H_GATE);
    assert_matrix_approx_eq(&hh, &I_GATE);

    // 2. X * X = I
    let xx = X_GATE.dot(&*X_GATE);
    assert_matrix_approx_eq(&xx, &I_GATE);

    // 3. RX(0) = I
    assert_matrix_approx_eq(&rx_gate(0.0), &I_GATE);

    // 4. RX(2*pi) = -I (Global Phase -1, Note: RX(2pi) = cos(pi)I - i*sin(pi)X = -I)
    let rx_2pi = rx_gate(2.0 * PI);
    let neg_eye = &*I_GATE * Complex::new(-1.0, 0.0);
    assert_matrix_approx_eq(&rx_2pi, &neg_eye);

    // 5. RZ(pi) = -i * Z
    // RZ(pi) = [[exp(-i*pi/2), 0], [0, exp(i*pi/2)]] = [[-i, 0], [0, i]] = -i * [[1, 0], [0, -1]] = -iZ
    let rz_pi = rz_gate(PI);
    let expected = &*Z_GATE * Complex::new(0.0, -1.0);
    assert_matrix_approx_eq(&rz_pi, &expected);
}

#[test]
fn test_all_nine_two_qubit_pauli_rotations_against_kronecker() {
    fn kron2(a: &Array2<Complex<f64>>, b: &Array2<Complex<f64>>) -> Array2<Complex<f64>> {
        let mut out = Array2::from_elem((4, 4), Complex::new(0.0, 0.0));
        for r0 in 0..2 {
            for r1 in 0..2 {
                for c0 in 0..2 {
                    for c1 in 0..2 {
                        out[[(r0 << 1) | r1, (c0 << 1) | c1]] = a[[r0, c0]] * b[[r1, c1]];
                    }
                }
            }
        }
        out
    }

    fn assert_close(a: &Array2<Complex<f64>>, b: &Array2<Complex<f64>>, tol: f64) {
        assert_eq!(a.shape(), b.shape(), "Matrix shapes differ");
        for (x, y) in a.iter().zip(b.iter()) {
            let diff = (x - y).norm();
            assert!(
                diff <= tol,
                "Matrices not equal. Diff: {diff}, Expected: {y}, Actual: {x}"
            );
        }
    }

    let eye4 = kron2(&I_GATE, &I_GATE);
    let neg_eye4 = &eye4 * Complex::new(-1.0, 0.0);
    let cases = [
        (StandardGate::PauliRXX, &*X_GATE, &*X_GATE),
        (StandardGate::PauliRXY, &*X_GATE, &*Y_GATE),
        (StandardGate::PauliRXZ, &*X_GATE, &*Z_GATE),
        (StandardGate::PauliRYX, &*Y_GATE, &*X_GATE),
        (StandardGate::PauliRYY, &*Y_GATE, &*Y_GATE),
        (StandardGate::PauliRYZ, &*Y_GATE, &*Z_GATE),
        (StandardGate::PauliRZX, &*Z_GATE, &*X_GATE),
        (StandardGate::PauliRZY, &*Z_GATE, &*Y_GATE),
        (StandardGate::PauliRZZ, &*Z_GATE, &*Z_GATE),
    ];

    for (gate, p, q) in cases {
        let pq = kron2(p, q);
        for theta in [0.0, 0.37, -1.23, PI / 2.0, PI, 2.0 * PI, 4.0 * PI] {
            let (s, c) = (theta / 2.0).sin_cos();
            let expected = &eye4 * Complex::new(c, 0.0) + &pq * Complex::new(0.0, -s);
            let actual = gate.matrix(&[theta]).unwrap();
            assert_close(&actual, &expected, 1e-12);
            assert_is_unitary(&actual, 1e-12);

            // Inverse check: R_PQ(theta) * R_PQ(-theta) = I
            let inv = gate.matrix(&[-theta]).unwrap();
            assert_close(&actual.dot(&*inv), &eye4, 1e-12);
        }
        assert_close(&gate.matrix(&[2.0 * PI]).unwrap(), &neg_eye4, 1e-12);
        assert_close(&gate.matrix(&[4.0 * PI]).unwrap(), &eye4, 1e-12);
    }

    // Legacy alias functions must match canonical functions exactly
    #[allow(deprecated)]
    {
        let theta = 0.73;
        assert_matrix_approx_eq(&rxx_gate(theta), &pauli_rxx_gate(theta));
        assert_matrix_approx_eq(&ryy_gate(theta), &pauli_ryy_gate(theta));
        assert_matrix_approx_eq(&rzx_gate(theta), &pauli_rzx_gate(theta));
        assert_matrix_approx_eq(&rzz_gate(theta), &pauli_rzz_gate(theta));
    }
}
