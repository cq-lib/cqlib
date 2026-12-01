// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2025-2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
//
// Any modifications or derivative works of this code must retain this
// copyright notice, and modified files need to carry a notice indicating
// that they have been altered from the originals.

//! Multi-controlled Pauli rotation synthesis primitives.
//!
//! This module provides a uniform entry point for all nine two-qubit Pauli
//! interaction rotations (`PauliRXX`, `PauliRXY`, `PauliRXZ`, `PauliRYX`,
//! `PauliRYY`, `PauliRYZ`, `PauliRZX`, `PauliRZY`, `PauliRZZ`). Each rotation
//! is reduced to a multi-controlled `PauliRZZ` decomposition via per-qubit
//! basis changes (`H` for `X`, `RX(π/2)` / `RX(−π/2)` for `Y`, identity for `Z`),
//! so that only one core synthesis algorithm (`MC-RZZ`) is maintained.

use super::rzz::{decompose_mc_rzz_n_clean, decompose_mc_rzz_no_aux};
use crate::circuit::gate::standard_gate::PauliAxis;
use crate::circuit::{ParameterValue, Qubit, StandardGate, operation::ValueOperation};
use crate::compile::error::CompilerError;
use std::f64::consts::PI;

const DECOMPOSE_PAULI_ROTATION_NAME: &str = "decompose.pauli_rotation";

/// Decomposes a multi-controlled two-qubit Pauli rotation without ancillary
/// qubits.
///
/// `rotation` must be one of the 9 two-qubit PauliR* rotation gates. `controls` are
/// applied only to the central `RZ` rotation inside the underlying MC-RZZ
/// decomposition. Inputs with no controls emit a bare standard gate.
///
/// # Errors
///
/// Returns [`CompilerError::TransformFailed`] when `rotation` is unsupported
/// or the underlying MC-RZZ synthesis fails.
pub fn decompose_pauli_rotation_no_aux(
    rotation: StandardGate,
    theta: &ParameterValue,
    controls: &[Qubit],
    first: Qubit,
    second: Qubit,
) -> Result<Vec<ValueOperation>, CompilerError> {
    decompose_pauli_rotation_with(
        rotation,
        theta,
        controls,
        first,
        second,
        |theta, controls| decompose_mc_rzz_no_aux(theta, controls, first, second),
    )
}

/// Decomposes a multi-controlled two-qubit Pauli rotation using clean
/// ancillas.
///
/// `rotation` must be one of the 9 two-qubit PauliR* rotation gates. The ancillary-
/// qubit contract is inherited from the underlying MC-RZZ decomposition.
///
/// # Errors
///
/// Returns [`CompilerError::TransformFailed`] when `rotation` is unsupported
/// or the underlying clean-ancilla MC-RZZ synthesis fails.
pub fn decompose_pauli_rotation_n_clean(
    rotation: StandardGate,
    theta: &ParameterValue,
    controls: &[Qubit],
    first: Qubit,
    second: Qubit,
    clean_ancillas: &[Qubit],
) -> Result<Vec<ValueOperation>, CompilerError> {
    decompose_pauli_rotation_with(
        rotation,
        theta,
        controls,
        first,
        second,
        |theta, controls| decompose_mc_rzz_n_clean(theta, controls, first, second, clean_ancillas),
    )
}

fn decompose_pauli_rotation_with(
    rotation: StandardGate,
    theta: &ParameterValue,
    controls: &[Qubit],
    first: Qubit,
    second: Qubit,
    mut decompose_rzz: impl FnMut(
        &ParameterValue,
        &[Qubit],
    ) -> Result<Vec<ValueOperation>, CompilerError>,
) -> Result<Vec<ValueOperation>, CompilerError> {
    let basis = basis_change_for(rotation)?;

    if first == second {
        return Err(CompilerError::TransformFailed {
            name: DECOMPOSE_PAULI_ROTATION_NAME,
            reason: format!(
                "Pauli rotation interaction qubits must be distinct; duplicate {first}"
            ),
        });
    }

    if controls.is_empty() {
        return Ok(vec![ValueOperation::from_standard(
            rotation,
            [first, second],
            [theta.clone()],
        )]);
    }

    let mut operations = Vec::new();
    emit_conjugations(&mut operations, &basis.pre, first, second);
    operations.extend(decompose_rzz(theta, controls)?);
    emit_conjugations(&mut operations, &basis.post, first, second);
    Ok(operations)
}

struct BasisChange {
    pre: Vec<Conjugation>,
    post: Vec<Conjugation>,
}

#[derive(Debug, Clone, Copy)]
struct Conjugation {
    gate: ConjugationGate,
    which: WhichQubit,
}

#[derive(Debug, Clone, Copy)]
enum ConjugationGate {
    H,
    RxPi2,
    RxNegPi2,
}

#[derive(Debug, Clone, Copy)]
enum WhichQubit {
    First,
    Second,
}

fn basis_change_for(rotation: StandardGate) -> Result<BasisChange, CompilerError> {
    let Some((p, q)) = rotation.pauli_rotation_axes() else {
        return Err(CompilerError::TransformFailed {
            name: DECOMPOSE_PAULI_ROTATION_NAME,
            reason: format!(
                "multi-controlled Pauli rotation decomposition supports only two-qubit PauliR* gates, got {rotation}"
            ),
        });
    };

    let mut pre = Vec::with_capacity(2);
    let mut post = Vec::with_capacity(2);
    for (axis, which) in [(p, WhichQubit::First), (q, WhichQubit::Second)] {
        match axis {
            PauliAxis::Z => {}
            PauliAxis::X => {
                pre.push(Conjugation {
                    gate: ConjugationGate::H,
                    which,
                });
                post.push(Conjugation {
                    gate: ConjugationGate::H,
                    which,
                });
            }
            PauliAxis::Y => {
                pre.push(Conjugation {
                    gate: ConjugationGate::RxPi2,
                    which,
                });
                post.push(Conjugation {
                    gate: ConjugationGate::RxNegPi2,
                    which,
                });
            }
        }
    }
    Ok(BasisChange { pre, post })
}

fn emit_conjugations(
    operations: &mut Vec<ValueOperation>,
    conjugations: &[Conjugation],
    first: Qubit,
    second: Qubit,
) {
    for conjugation in conjugations {
        let qubit = match conjugation.which {
            WhichQubit::First => first,
            WhichQubit::Second => second,
        };
        match conjugation.gate {
            ConjugationGate::H => {
                operations.push(ValueOperation::from_standard(StandardGate::H, [qubit], []));
            }
            ConjugationGate::RxPi2 => {
                operations.push(ValueOperation::from_standard(
                    StandardGate::RX,
                    [qubit],
                    [ParameterValue::Fixed(PI / 2.0)],
                ));
            }
            ConjugationGate::RxNegPi2 => {
                operations.push(ValueOperation::from_standard(
                    StandardGate::RX,
                    [qubit],
                    [ParameterValue::Fixed(-PI / 2.0)],
                ));
            }
        }
    }
}
