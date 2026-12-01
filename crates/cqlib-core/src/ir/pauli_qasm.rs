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

//! Shared OpenQASM 2.0 / 3.0 metadata for two-qubit Pauli rotation gates.

use crate::circuit::StandardGate;

#[derive(Clone, Copy, Debug)]
pub(crate) struct QasmPauliRotationSpec {
    pub gate: StandardGate,
    pub export_name: &'static str,
    pub import_alias: Option<&'static str>,
    pub definition: &'static str,
    pub alias_definition: Option<&'static str>,
}

pub(crate) const QASM_PAULI_ROTATIONS: [QasmPauliRotationSpec; 9] = [
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRXX,
        export_name: "rxx",
        import_alias: Some("paulirxx"),
        definition: "gate rxx(theta) a,b { h a; h b; cx a,b; rz(theta) b; cx a,b; h a; h b; }",
        alias_definition: Some(
            "gate paulirxx(theta) a,b { h a; h b; cx a,b; rz(theta) b; cx a,b; h a; h b; }",
        ),
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRXY,
        export_name: "paulirxy",
        import_alias: None,
        definition: "gate paulirxy(theta) a,b { h a; rx(pi/2) b; cx a,b; rz(theta) b; cx a,b; rx(-pi/2) b; h a; }",
        alias_definition: None,
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRXZ,
        export_name: "paulirxz",
        import_alias: None,
        definition: "gate paulirxz(theta) a,b { h a; cx a,b; rz(theta) b; cx a,b; h a; }",
        alias_definition: None,
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRYX,
        export_name: "pauliryx",
        import_alias: None,
        definition: "gate pauliryx(theta) a,b { rx(pi/2) a; h b; cx a,b; rz(theta) b; cx a,b; h b; rx(-pi/2) a; }",
        alias_definition: None,
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRYY,
        export_name: "ryy",
        import_alias: Some("pauliryy"),
        definition: "gate ryy(theta) a,b { rx(pi/2) a; rx(pi/2) b; cx a,b; rz(theta) b; cx a,b; rx(-pi/2) a; rx(-pi/2) b; }",
        alias_definition: Some(
            "gate pauliryy(theta) a,b { rx(pi/2) a; rx(pi/2) b; cx a,b; rz(theta) b; cx a,b; rx(-pi/2) a; rx(-pi/2) b; }",
        ),
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRYZ,
        export_name: "pauliryz",
        import_alias: None,
        definition: "gate pauliryz(theta) a,b { rx(pi/2) a; cx a,b; rz(theta) b; cx a,b; rx(-pi/2) a; }",
        alias_definition: None,
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRZX,
        export_name: "rzx",
        import_alias: Some("paulirzx"),
        definition: "gate rzx(theta) a,b { h b; cx a,b; rz(theta) b; cx a,b; h b; }",
        alias_definition: Some(
            "gate paulirzx(theta) a,b { h b; cx a,b; rz(theta) b; cx a,b; h b; }",
        ),
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRZY,
        export_name: "paulirzy",
        import_alias: None,
        definition: "gate paulirzy(theta) a,b { rx(pi/2) b; cx a,b; rz(theta) b; cx a,b; rx(-pi/2) b; }",
        alias_definition: None,
    },
    QasmPauliRotationSpec {
        gate: StandardGate::PauliRZZ,
        export_name: "rzz",
        import_alias: Some("paulirzz"),
        definition: "gate rzz(theta) a,b { cx a,b; rz(theta) b; cx a,b; }",
        alias_definition: Some("gate paulirzz(theta) a,b { cx a,b; rz(theta) b; cx a,b; }"),
    },
];

pub(crate) fn qasm_pauli_rotation_by_gate(
    gate: StandardGate,
) -> Option<&'static QasmPauliRotationSpec> {
    QASM_PAULI_ROTATIONS.iter().find(|spec| spec.gate == gate)
}

pub(crate) fn qasm_pauli_rotation_by_export_name(
    name: &str,
) -> Option<&'static QasmPauliRotationSpec> {
    QASM_PAULI_ROTATIONS
        .iter()
        .find(|spec| spec.export_name == name)
}

pub(crate) fn qasm_pauli_rotation_by_import_name(name: &str) -> Option<StandardGate> {
    QASM_PAULI_ROTATIONS
        .iter()
        .find(|spec| spec.export_name == name || spec.import_alias == Some(name))
        .map(|spec| spec.gate)
}
