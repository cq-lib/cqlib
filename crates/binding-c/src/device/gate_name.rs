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

//! Standard-gate name resolution for the C ABI.

use cqlib_core::circuit::gate::StandardGate;

/// Resolves a standard-gate name (e.g. `"H"`, `"CX"`, `"PauliRZZ"`) to a
/// [`StandardGate`], preserving the C ABI's case-sensitive lookup contract.
///
/// Accepts all 41 canonical names (`StandardGate::name()`), uppercase
/// underscore aliases (`"PAULI_RXX"`..`"PAULI_RZZ"`), the 4 legacy two-qubit
/// Pauli aliases (`"RXX"`, `"RYY"`, `"RZX"`, `"RZZ"`), and `"fSim"`.
pub(crate) fn standard_gate_from_name(name: &str) -> Option<StandardGate> {
    let gate = StandardGate::from_name(name)?;
    if name == gate.name()
        || matches!(
            name,
            "RXX"
                | "RYY"
                | "RZX"
                | "RZZ"
                | "fSim"
                | "PAULI_RXX"
                | "PAULI_RXY"
                | "PAULI_RXZ"
                | "PAULI_RYX"
                | "PAULI_RYY"
                | "PAULI_RYZ"
                | "PAULI_RZX"
                | "PAULI_RZY"
                | "PAULI_RZZ"
        )
    {
        Some(gate)
    } else {
        None
    }
}
