# This code is part of Cqlib.
#
# (C) Copyright China Telecom Quantum Group 2026
#
# This code is licensed under the Apache License, Version 2.0. You may
# obtain a copy of this license in the LICENSE.txt file in the root directory
# of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
#
# Any modifications or derivative works of this code must retain this
# copyright notice, and modified files need to carry a notice indicating
# that they have been altered from the originals.

"""Tests for two-qubit Pauli rotation canonical APIs and legacy deprecations."""

import subprocess
import sys
import warnings

import numpy as np
import pytest

from cqlib.circuit import Circuit, Instruction, Parameter
from cqlib.circuit import gates as gates_module
from cqlib.circuit.gates import StandardGate
from cqlib.compile import CompileTarget
from cqlib.compile.transform.target_basis import TargetBasisLowerer
from cqlib.device import NoiseModel, TwoQubitNoise
from cqlib.qis.state import DensityMatrix, DensityMatrixNoise, Statevector

ALL_NINE_PAULI_GATES = [
    ("PauliRXX", "pauli_rxx", "apply_pauli_rxx"),
    ("PauliRXY", "pauli_rxy", "apply_pauli_rxy"),
    ("PauliRXZ", "pauli_rxz", "apply_pauli_rxz"),
    ("PauliRYX", "pauli_ryx", "apply_pauli_ryx"),
    ("PauliRYY", "pauli_ryy", "apply_pauli_ryy"),
    ("PauliRYZ", "pauli_ryz", "apply_pauli_ryz"),
    ("PauliRZX", "pauli_rzx", "apply_pauli_rzx"),
    ("PauliRZY", "pauli_rzy", "apply_pauli_rzy"),
    ("PauliRZZ", "pauli_rzz", "apply_pauli_rzz"),
]

LEGACY_ALIASES = [
    ("RXX", "PauliRXX", "rxx", "pauli_rxx", "apply_rxx", "apply_pauli_rxx"),
    ("RYY", "PauliRYY", "ryy", "pauli_ryy", "apply_ryy", "apply_pauli_ryy"),
    ("RZX", "PauliRZX", "rzx", "pauli_rzx", "apply_rzx", "apply_pauli_rzx"),
    ("RZZ", "PauliRZZ", "rzz", "pauli_rzz", "apply_rzz", "apply_pauli_rzz"),
]


def test_clean_import_emits_no_deprecation_warnings():
    """Importing cqlib and cqlib.circuit.gates must emit zero deprecation warnings."""
    result = subprocess.run(
        [
            sys.executable,
            "-W",
            "error::DeprecationWarning",
            "-c",
            "import cqlib; import cqlib.circuit.gates",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize("canonical,circ_method,qis_method", ALL_NINE_PAULI_GATES)
def test_canonical_pauli_gates_and_repr(canonical, circ_method, qis_method):
    """All 9 canonical PauliR* attributes, repr, circuit, and QIS methods work."""
    gate = getattr(StandardGate, canonical)
    mod_gate = getattr(gates_module, canonical)
    assert gate is mod_gate
    assert gate.num_qubits == 2
    assert gate.num_params == 1
    assert gate.num_ctrl_qubits == 0
    assert repr(gate) == f"StandardGate.{canonical}"
    assert repr(gate(0.5)) == f"StandardGate.{canonical}(0.5)"
    assert StandardGate.from_name(canonical) == gate
    assert StandardGate.from_name(canonical.lower()) == gate
    underscore = "PAULI_" + canonical[5:]
    assert StandardGate.from_name(underscore) == gate
    assert Instruction.from_name(canonical).name == canonical

    qc = Circuit(2)
    getattr(qc, circ_method)(0, 1, 0.4)
    assert len(qc) == 1
    assert qc[0].instruction.name == canonical

    sv_direct = Statevector(2)
    sv_direct.apply_h(0)
    getattr(sv_direct, qis_method)(0, 1, 0.4)
    sv_ref = Statevector(2)
    sv_ref.apply_h(0)
    sv_ref.apply_standard_gate(gate, [0, 1], [0.4])
    assert np.allclose(sv_direct.data, sv_ref.data, atol=1e-12)

    dm_direct = DensityMatrix(2)
    dm_direct.apply_h(0)
    getattr(dm_direct, qis_method)(0, 1, 0.4)
    dm_ref = DensityMatrix(2)
    dm_ref.apply_h(0)
    dm_ref.apply_standard_gate(gate, [0, 1], [0.4])
    assert np.allclose(dm_direct.data, dm_ref.data, atol=1e-12)

    noise = NoiseModel()
    noise.add_two_qubit_error(gate, 0, 1, TwoQubitNoise.depolarizing(0.05))
    dmn_direct = DensityMatrixNoise(2, noise)
    dmn_direct.apply_h(0)
    getattr(dmn_direct, qis_method)(0, 1, 0.4)
    qc_noise = Circuit(2)
    qc_noise.h(0)
    getattr(qc_noise, circ_method)(0, 1, 0.4)
    dmn_ref = DensityMatrixNoise.from_circuit(qc_noise, noise)
    assert np.allclose(dmn_direct.probabilities(), dmn_ref.probabilities(), atol=1e-12)


def test_rxy_remains_single_qubit_without_warning():
    """RXY is a 1-qubit 2-param gate and must never emit DeprecationWarning."""
    assert StandardGate.RXY is gates_module.RXY
    assert StandardGate.RXY.num_qubits == 1
    assert StandardGate.RXY.num_params == 2
    assert repr(StandardGate.RXY) == "StandardGate.RXY"
    assert StandardGate.from_name("RXY") == StandardGate.RXY
    assert StandardGate.from_name("rxy") == StandardGate.RXY
    assert Instruction.from_name("RXY").name == "RXY"
    assert StandardGate.RXY != StandardGate.PauliRXY


@pytest.mark.parametrize("bare_name", ["RXZ", "RYX", "RYZ", "RZY"])
def test_bare_new_pauli_names_rejected(bare_name):
    """Bare names for the 5 newly added Pauli gates are rejected."""
    with pytest.raises(ValueError):
        StandardGate.from_name(bare_name)
    with pytest.raises(ValueError):
        Instruction.from_name(bare_name)


@pytest.mark.parametrize(
    "legacy,canonical,_c_old,_c_new,_q_old,_q_new",
    LEGACY_ALIASES,
)
def test_legacy_class_and_module_aliases(
    legacy, canonical, _c_old, _c_new, _q_old, _q_new
):
    """Legacy class descriptors & module aliases warn and preserve object identity."""
    canonical_gate = getattr(StandardGate, canonical)

    with pytest.warns(DeprecationWarning, match=canonical):
        cls_gate = getattr(StandardGate, legacy)
    assert cls_gate is canonical_gate

    # Read-only data descriptor rejects instance-level setattr and delattr
    with pytest.raises(AttributeError, match="read-only"):
        setattr(StandardGate.H, legacy, StandardGate.X)
    with pytest.raises(AttributeError, match="read-only"):
        delattr(StandardGate.H, legacy)

    # Module-level __getattr__ warns every time and does not cache in globals()
    assert legacy not in vars(gates_module)
    with pytest.warns(DeprecationWarning, match=canonical):
        mod_gate_1 = getattr(gates_module, legacy)
    assert mod_gate_1 is canonical_gate
    assert legacy not in vars(gates_module)
    with pytest.warns(DeprecationWarning, match=canonical):
        mod_gate_2 = getattr(gates_module, legacy)
    assert mod_gate_2 is canonical_gate


def test_legacy_aliases_remain_available_in_star_imports():
    """Deprecated aliases stay in __all__ until their planned removal."""
    for legacy, *_ in LEGACY_ALIASES:
        assert legacy in gates_module.__all__

    namespace: dict[str, object] = {}
    with pytest.warns(DeprecationWarning) as caught:
        exec("from cqlib.circuit.gates import *", namespace)

    messages = [str(item.message) for item in caught]
    for legacy, canonical, *_ in LEGACY_ALIASES:
        assert namespace[legacy] is getattr(StandardGate, canonical)
        assert (
            f"cqlib.circuit.gates.{legacy} is deprecated; use {canonical} instead"
            in messages
        )


@pytest.mark.parametrize(
    "legacy,canonical,_c_old,_c_new,_q_old,_q_new",
    LEGACY_ALIASES,
)
def test_legacy_name_lookups_warn(legacy, canonical, _c_old, _c_new, _q_old, _q_new):
    """String lookup entrypoints warn on legacy bare names."""
    canonical_gate = getattr(StandardGate, canonical)

    for variant in (legacy, legacy.lower()):
        with pytest.warns(DeprecationWarning, match=canonical):
            assert StandardGate.from_name(variant) == canonical_gate
        with pytest.warns(DeprecationWarning, match=canonical):
            assert Instruction.from_name(variant).name == canonical
        with pytest.warns(DeprecationWarning, match=canonical):
            target = CompileTarget.basis(["H", variant])
        assert target.kind == "basis"
        with pytest.warns(DeprecationWarning, match=canonical):
            lowerer = TargetBasisLowerer(["H", variant])
        assert any(inst.name == canonical for inst in lowerer.target_basis)


@pytest.mark.parametrize(
    "legacy,canonical,c_old,c_new,q_old,q_new",
    LEGACY_ALIASES,
)
def test_legacy_methods_warn_and_do_not_mutate_on_error(
    legacy, canonical, c_old, c_new, q_old, q_new
):
    """Legacy Circuit/QIS methods warn first and leave state clean on error."""
    theta = Parameter("theta")

    # Circuit: normal warning path matches canonical
    qc_old = Circuit(2)
    with pytest.warns(DeprecationWarning, match=c_new):
        getattr(qc_old, c_old)(0, 1, theta)
    qc_new = Circuit(2)
    getattr(qc_new, c_new)(0, 1, theta)
    assert len(qc_old) == len(qc_new) == 1
    assert qc_old[0].instruction.name == canonical

    # Circuit: escalated warning leaves circuit untouched
    qc_err = Circuit(2)
    with warnings.catch_warnings():
        warnings.simplefilter("error", DeprecationWarning)
        with pytest.raises(DeprecationWarning):
            getattr(qc_err, c_old)(0, 1, 0.5)
    assert len(qc_err) == 0

    # Statevector: normal warning matches canonical; error leaves state untouched
    sv_old = Statevector(2)
    sv_old.apply_h(0)
    with pytest.warns(DeprecationWarning, match=q_new):
        getattr(sv_old, q_old)(0, 1, 0.7)
    sv_new = Statevector(2)
    sv_new.apply_h(0)
    getattr(sv_new, q_new)(0, 1, 0.7)
    assert np.allclose(sv_old.data, sv_new.data, atol=1e-12)

    sv_err = Statevector(2)
    sv_err.apply_h(0)
    before_sv = sv_err.data.copy()
    with warnings.catch_warnings():
        warnings.simplefilter("error", DeprecationWarning)
        with pytest.raises(DeprecationWarning):
            getattr(sv_err, q_old)(0, 1, 0.7)
    assert np.array_equal(sv_err.data, before_sv)

    # DensityMatrix: normal warning matches canonical; error leaves state untouched
    dm_old = DensityMatrix(2)
    dm_old.apply_h(0)
    with pytest.warns(DeprecationWarning, match=q_new):
        getattr(dm_old, q_old)(0, 1, 0.7)
    dm_new = DensityMatrix(2)
    dm_new.apply_h(0)
    getattr(dm_new, q_new)(0, 1, 0.7)
    assert np.allclose(dm_old.data, dm_new.data, atol=1e-12)

    dm_err = DensityMatrix(2)
    dm_err.apply_h(0)
    before_dm = dm_err.data.copy()
    with warnings.catch_warnings():
        warnings.simplefilter("error", DeprecationWarning)
        with pytest.raises(DeprecationWarning):
            getattr(dm_err, q_old)(0, 1, 0.7)
    assert np.array_equal(dm_err.data, before_dm)

    # DensityMatrixNoise: normal warning matches canonical; error leaves state clean
    dmn_old = DensityMatrixNoise(2, NoiseModel())
    dmn_old.apply_h(0)
    with pytest.warns(DeprecationWarning, match=q_new):
        getattr(dmn_old, q_old)(0, 1, 0.7)
    dmn_new = DensityMatrixNoise(2, NoiseModel())
    dmn_new.apply_h(0)
    getattr(dmn_new, q_new)(0, 1, 0.7)
    assert np.allclose(dmn_old.probabilities(), dmn_new.probabilities(), atol=1e-12)

    dmn_err = DensityMatrixNoise(2, NoiseModel())
    dmn_err.apply_h(0)
    before_dmn = dmn_err.probabilities().copy()
    with warnings.catch_warnings():
        warnings.simplefilter("error", DeprecationWarning)
        with pytest.raises(DeprecationWarning):
            getattr(dmn_err, q_old)(0, 1, 0.7)
    assert np.array_equal(dmn_err.probabilities(), before_dmn)
