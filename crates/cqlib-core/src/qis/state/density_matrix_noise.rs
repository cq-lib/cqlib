// This code is part of Cqlib.
// Modified to support reproducible state sampling.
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

use crate::circuit::gate::directive::Directive;
use crate::circuit::{CircuitParam, Instruction, Measurement, Qubit, StandardGate};
use crate::device::noise::{NoiseModel, OperationKey};
use crate::device::{ExecutionResult, Outcome};
use crate::qis::error::QisError;
use crate::qis::state::density_matrix::DensityMatrix;
use ndarray::Array2;
use num_complex::Complex64;
use std::collections::HashMap;

/// A density matrix quantum simulator with noise modeling capabilities.
///
/// This simulator wraps the [`DensityMatrix`] kernel and automatically applies
/// Kraus operator noise after each quantum gate based on a configurable
/// [`NoiseModel`]. It supports both interactive gate-by-gate simulation and
/// batch circuit execution.
///
/// # Examples
///
/// Basic usage with bit-flip noise on X gates:
///
/// ```
/// use cqlib_core::device::{NoiseModel, noise::SingleQubitNoise};
/// use cqlib_core::circuit::StandardGate;
/// use cqlib_core::qis::DensityMatrixNoise;
/// use cqlib_core::circuit::Qubit;
///
/// let mut noise_model = NoiseModel::new();
/// noise_model.add_single_qubit_error(
///     StandardGate::X,
///     Qubit::new(0),
///     SingleQubitNoise::BitFlip(0.01),
/// ).unwrap();
///
/// let mut sim = DensityMatrixNoise::new(1, Some(noise_model));
/// sim.apply_x(0);
///
/// let probs = sim.probabilities();
/// // P(|1>) ≈ 0.99 due to 1% bit-flip noise
/// ```
///
/// Circuit-based simulation:
///
/// ```
/// use cqlib_core::circuit::{Circuit, Qubit};
/// use cqlib_core::qis::DensityMatrixNoise;
///
/// let mut circuit = Circuit::new(2);
/// circuit.h(Qubit::new(0)).unwrap();
/// circuit.cx(Qubit::new(0), Qubit::new(1)).unwrap();
///
/// let sim = DensityMatrixNoise::from_circuit(&circuit, None).unwrap();
/// let probs = sim.probabilities();
/// ```
#[derive(Debug, Clone)]
pub struct DensityMatrixNoise {
    /// The underlying density matrix state.
    pub state: DensityMatrix,
    /// Optional noise model applied to gate operations.
    pub noise_model: Option<NoiseModel>,
}

impl DensityMatrixNoise {
    /// Creates a new simulator with the specified number of qubits and optional noise model.
    ///
    /// # Arguments
    ///
    /// * `num_qubits` - The number of qubits in the quantum system.
    /// * `noise_model` - Optional [`NoiseModel`] defining gate and readout errors.
    ///
    /// # Examples
    ///
    /// ```
    /// use cqlib_core::qis::DensityMatrixNoise;
    ///
    /// // Simulator without noise (ideal simulation)
    /// let sim = DensityMatrixNoise::new(3, None);
    ///
    /// // Simulator with empty noise model
    /// let sim = DensityMatrixNoise::new(2, Some(cqlib_core::device::NoiseModel::new()));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the dimension is unrepresentable or allocation fails.
    /// Use [`Self::try_new`] to receive an error instead.
    pub fn new(num_qubits: usize, noise_model: Option<NoiseModel>) -> Self {
        Self::try_new(num_qubits, noise_model).expect("cannot allocate noisy density matrix")
    }

    /// Fallible ground-state constructor, preserving the supplied noise model.
    ///
    /// # Errors
    ///
    /// Returns [`QisError::InvalidParameterValue`] for an unrepresentable
    /// dimension, or [`QisError::UnsupportedOperation`] if allocation fails.
    pub fn try_new(num_qubits: usize, noise_model: Option<NoiseModel>) -> Result<Self, QisError> {
        Ok(Self {
            state: DensityMatrix::try_new(num_qubits)?,
            noise_model,
        })
    }

    /// Simulates a circuit, applying noise after each operation.
    ///
    /// The circuit is decomposed into basis gates before execution. Noise is
    /// applied according to the noise model immediately following each gate.
    ///
    /// # Arguments
    ///
    /// * `circuit` - The quantum circuit to simulate.
    /// * `noise_model` - Optional [`NoiseModel`] for noise injection.
    ///
    /// # Errors
    ///
    /// Returns [`QisError::CircuitError`] if the circuit contains unsupported operations
    /// (e.g., control flow gates) or invalid parameters.
    ///
    /// # Examples
    ///
    /// ```
    /// use cqlib_core::circuit::{Circuit, Qubit, StandardGate};
    /// use cqlib_core::device::{NoiseModel, noise::SingleQubitNoise};
    /// use cqlib_core::qis::DensityMatrixNoise;
    ///
    /// let mut circuit = Circuit::new(2);
    /// circuit.h(Qubit::new(0)).unwrap();
    /// circuit.cz(Qubit::new(0), Qubit::new(1)).unwrap();
    ///
    /// let mut noise_model = NoiseModel::new();
    /// noise_model.add_single_qubit_error(
    ///     StandardGate::H,
    ///     Qubit::new(0),
    ///     SingleQubitNoise::Depolarizing(0.001),
    /// ).unwrap();
    ///
    /// let sim = DensityMatrixNoise::from_circuit(&circuit, Some(noise_model)).unwrap();
    /// ```
    pub fn from_circuit(
        circuit: &crate::circuit::Circuit,
        noise_model: Option<NoiseModel>,
    ) -> Result<Self, QisError> {
        let mut dms = Self {
            state: DensityMatrix::try_new(circuit.num_qubits())?,
            noise_model,
        };
        dms.apply_circuit(circuit)?;
        Ok(dms)
    }

    /// Applies a quantum circuit to this noisy density matrix in-place.
    ///
    /// Once bound to circuit qubit IDs, subsequent circuits must have the same
    /// IDs in the same order. The mapping is committed only on success; gates
    /// completed before an error are not rolled back.
    ///
    /// As in `from_circuit`, terminal measurements are ignored. A measured qubit
    /// used by a later gate or Reset is rejected before the state is changed.
    /// Independent gates, repeated measurements, Barrier, Delay, and Store are allowed.
    ///
    /// The circuit is first decomposed into basis gates via [`Circuit::decompose`],
    /// then each operation is applied sequentially. Noise is applied according to
    /// the noise model immediately following each gate.
    ///
    /// # Arguments
    /// * `circuit` - The circuit to apply. Must have the same number of qubits
    ///   as this density matrix.
    ///
    /// # Returns
    /// * `Ok(())` - If all operations were applied successfully
    /// * `Err(QisError)` - If the circuit cannot be simulated
    ///
    /// # Errors
    /// - [`QisError::InvalidStateDimension`] if `circuit.num_qubits()` does not match
    /// - [`QisError::UnsupportedOperation`] if the circuit contains classical control flow
    /// - [`QisError::CircuitError`] if a gate lacks a matrix representation, contains
    ///   unresolved symbolic parameters, or a referenced qubit is not found
    pub fn apply_circuit(&mut self, circuit: &crate::circuit::Circuit) -> Result<(), QisError> {
        if circuit.num_qubits() != self.state.num_qubits {
            return Err(QisError::InvalidStateDimension(circuit.num_qubits()));
        }
        if circuit
            .operations()
            .iter()
            .any(|op| matches!(op.instruction, Instruction::ClassicalControl(_)))
        {
            return Err(QisError::UnsupportedOperation(
                "classical control flow is not supported in noisy density matrix simulation"
                    .to_string(),
            ));
        }
        let circuit = circuit.decompose()?;
        super::validate_terminal_measurements(&circuit)?;
        let sim = self;

        let qubit_map = super::prepare_qubit_map(&circuit.qubits(), &sim.state.qubit_map)?;

        let parameter_values: Vec<Option<f64>> = circuit
            .parameters()
            .iter()
            .map(|p| p.evaluate(&None).ok())
            .collect();

        // Expose labels to gate-noise lookup during execution, restoring the
        // previous binding on error (already executed gates are not rolled back).
        let previous_map = sim.state.qubit_map.replace(qubit_map);
        let result = (|| {
            for op in circuit.operations() {
                let params: Vec<f64> = op
                    .params
                    .iter()
                    .map(|p| match p {
                        CircuitParam::Fixed(v) => Ok(*v),
                        CircuitParam::Index(idx) => parameter_values
                            .get(*idx as usize)
                            .copied()
                            .flatten()
                            .ok_or(QisError::CircuitError(
                                crate::circuit::CircuitError::SymbolicParameterError,
                            )),
                    })
                    .collect::<Result<Vec<_>, QisError>>()?;

                let qs: Result<Vec<usize>, QisError> = op
                    .qubits
                    .iter()
                    .map(|q| {
                        sim.state
                            .qubit_map
                            .as_ref()
                            .unwrap()
                            .get(q)
                            .copied()
                            .ok_or_else(|| {
                                QisError::CircuitError(crate::circuit::CircuitError::QubitNotFound(
                                    q.id(),
                                ))
                            })
                    })
                    .collect();
                let qs = qs?;

                match &op.instruction {
                    Instruction::Standard(gate) => {
                        sim.apply_standard_gate_noise(*gate, &qs, &params)?;
                    }
                    Instruction::McGate(mc_gate) => {
                        let num_controls = mc_gate.num_ctrl_qubits();
                        let base_gate = mc_gate.base_gate();

                        match (num_controls, *base_gate) {
                            (0, StandardGate::GPhase) => {
                                sim.apply_standard_gate_noise(*base_gate, &qs, &params)?
                            }
                            (1, StandardGate::X) => sim.apply_cx(qs[0], qs[1])?,
                            (1, StandardGate::Y) => sim.apply_cy(qs[0], qs[1])?,
                            (1, StandardGate::Z) => sim.apply_cz(qs[0], qs[1])?,
                            (1, StandardGate::RX) => sim.apply_crx(qs[0], qs[1], params[0])?,
                            (1, StandardGate::RY) => sim.apply_cry(qs[0], qs[1], params[0])?,
                            (1, StandardGate::RZ) => sim.apply_crz(qs[0], qs[1], params[0])?,
                            (2, StandardGate::X) => sim.apply_ccx(qs[0], qs[1], qs[2])?,
                            _ => {
                                let matrix = mc_gate.matrix(&params).map_err(|_| {
                                    QisError::CircuitError(
                                        crate::circuit::CircuitError::NoMatrixRepresentation,
                                    )
                                })?;
                                sim.apply_unitary_gate(&qs, &matrix)?;
                                sim.apply_noise(*base_gate, &qs)?;
                            }
                        }
                    }
                    Instruction::UnitaryGate(u_gate) => {
                        if u_gate.matrix_repr().is_none() {
                            return Err(QisError::CircuitError(
                                crate::circuit::CircuitError::NoMatrixRepresentation,
                            ));
                        }
                        let matrix = u_gate.matrix_for_params_in_gate_order(&params)?;
                        sim.apply_unitary_gate(&qs, matrix.as_ref())?;
                        sim.apply_noise(StandardGate::U, &qs)?;
                    }
                    Instruction::CircuitGate(_) => {
                        return Err(QisError::CircuitError(
                            crate::circuit::CircuitError::InvalidOperation(
                                "CircuitGate should have been decomposed".to_string(),
                            ),
                        ));
                    }
                    Instruction::Directive(directive) => match directive {
                        Directive::Barrier => {}
                        Directive::Measure => {
                            return Err(QisError::UnsupportedOperation(
                            "legacy Measure directive is not supported by noisy density matrix circuit evolution; use Circuit::measure as an output declaration".to_string(),
                        ));
                        }
                        Directive::Reset => {
                            let qubit = qs[0];
                            sim.reset(qubit)?;
                        }
                    },
                    Instruction::Delay => continue,
                    Instruction::ClassicalControl(_) => {
                        return Err(QisError::UnsupportedOperation(
                        "classical control flow is not supported in noisy density matrix simulation"
                            .to_string(),
                    ));
                    }
                    Instruction::ClassicalData(_) => {}
                }
            }
            Ok(())
        })();
        if result.is_err() {
            sim.state.qubit_map = previous_map;
        }
        result
    }

    /// Applies a standard gate and then applies any matching gate noise.
    ///
    /// This is the noisy simulator's standard-gate entry point. It validates and
    /// applies the ideal gate through the underlying density matrix, then queries
    /// the configured [`NoiseModel`] for noise on the same gate and qubits. If no
    /// noise model or matching noise entry exists, only the ideal gate is applied.
    ///
    /// # Errors
    /// Returns [`QisError`] if the ideal gate application fails, the gate arity or
    /// parameter count is invalid, or the configured noise operation fails.
    pub fn apply_standard_gate_noise(
        &mut self,
        gate: StandardGate,
        qs: &[usize],
        params: &[f64],
    ) -> Result<(), QisError> {
        if qs.len() != gate.num_qubits() {
            return Err(QisError::InvalidParameterValue(format!(
                "Gate {:?} requires {} qubits, got {}",
                gate,
                gate.num_qubits(),
                qs.len()
            )));
        }
        if params.len() != gate.num_params() {
            return Err(QisError::InvalidParameterValue(format!(
                "Gate {:?} requires {} parameters, got {}",
                gate,
                gate.num_params(),
                params.len()
            )));
        }
        match gate {
            StandardGate::I => {
                if qs[0] >= self.state.num_qubits {
                    return Err(QisError::IndexOutOfBounds {
                        index: qs[0],
                        max: self.state.num_qubits.saturating_sub(1),
                    });
                }
                self.apply_noise(StandardGate::I, qs)?;
            }
            StandardGate::X => self.apply_x(qs[0])?,
            StandardGate::Y => self.apply_y(qs[0])?,
            StandardGate::Z => self.apply_z(qs[0])?,
            StandardGate::H => self.apply_h(qs[0])?,
            StandardGate::S => self.apply_s(qs[0])?,
            StandardGate::SDG => self.apply_sdg(qs[0])?,
            StandardGate::T => self.apply_t(qs[0])?,
            StandardGate::TDG => self.apply_tdg(qs[0])?,
            StandardGate::RX => self.apply_rx(qs[0], params[0])?,
            StandardGate::RY => self.apply_ry(qs[0], params[0])?,
            StandardGate::RZ => self.apply_rz(qs[0], params[0])?,
            StandardGate::Phase => self.apply_phase(qs[0], params[0])?,
            StandardGate::X2P => self.apply_x2p(qs[0])?,
            StandardGate::X2M => self.apply_x2m(qs[0])?,
            StandardGate::Y2P => self.apply_y2p(qs[0])?,
            StandardGate::Y2M => self.apply_y2m(qs[0])?,
            StandardGate::RXY => self.apply_rxy(qs[0], params[0], params[1])?,
            StandardGate::XY => self.apply_xy(qs[0], params[0])?,
            StandardGate::XY2P => self.apply_xy2p(qs[0], params[0])?,
            StandardGate::XY2M => self.apply_xy2m(qs[0], params[0])?,
            StandardGate::U => self.apply_u(qs[0], params[0], params[1], params[2])?,
            StandardGate::GPhase => self.apply_gphase(params[0])?,

            StandardGate::CX => self.apply_cx(qs[0], qs[1])?,
            StandardGate::CY => self.apply_cy(qs[0], qs[1])?,
            StandardGate::CZ => self.apply_cz(qs[0], qs[1])?,
            StandardGate::SWAP => self.apply_swap(qs[0], qs[1])?,
            StandardGate::PauliRXX => self.apply_pauli_rxx(qs[0], qs[1], params[0])?,
            StandardGate::PauliRXY => self.apply_pauli_rxy(qs[0], qs[1], params[0])?,
            StandardGate::PauliRXZ => self.apply_pauli_rxz(qs[0], qs[1], params[0])?,
            StandardGate::PauliRYX => self.apply_pauli_ryx(qs[0], qs[1], params[0])?,
            StandardGate::PauliRYY => self.apply_pauli_ryy(qs[0], qs[1], params[0])?,
            StandardGate::PauliRYZ => self.apply_pauli_ryz(qs[0], qs[1], params[0])?,
            StandardGate::PauliRZX => self.apply_pauli_rzx(qs[0], qs[1], params[0])?,
            StandardGate::PauliRZY => self.apply_pauli_rzy(qs[0], qs[1], params[0])?,
            StandardGate::PauliRZZ => self.apply_pauli_rzz(qs[0], qs[1], params[0])?,

            StandardGate::CRX => self.apply_crx(qs[0], qs[1], params[0])?,
            StandardGate::CRY => self.apply_cry(qs[0], qs[1], params[0])?,
            StandardGate::CRZ => self.apply_crz(qs[0], qs[1], params[0])?,

            StandardGate::CCX => self.apply_ccx(qs[0], qs[1], qs[2])?,

            StandardGate::FSIM => self.apply_fsim(qs[0], qs[1], params[0], params[1])?,
        }
        Ok(())
    }

    /// Converts 2D Kraus operators to flat vectors for the density matrix kernel.
    fn convert_kraus_ops(&self, ops: &[Array2<Complex64>]) -> Vec<Vec<Complex64>> {
        ops.iter()
            .map(|op| op.iter().copied().collect::<Vec<Complex64>>())
            .collect()
    }

    /// Resolves a storage position to its noise-model qubit ID.
    /// Callers validate positions before looking up noise.
    fn noise_qubit(&self, position: usize) -> Qubit {
        self.state
            .qubit_map
            .as_ref()
            .and_then(|map| {
                map.iter()
                    .find_map(|(&qubit, &index)| (index == position).then_some(qubit))
            })
            .unwrap_or_else(|| Qubit::new(position as u32))
    }

    /// Applies noise channels associated with a gate operation.
    ///
    /// Looks up the noise model for errors associated with `gate` on `qubits`,
    /// converts them to Kraus operators, and applies them to the state.
    /// Supports single-qubit, two-qubit, and three-qubit gates.
    fn apply_noise(&mut self, gate: StandardGate, qubits: &[usize]) -> Result<(), QisError> {
        if let Some(noise_model) = &self.noise_model {
            if qubits.len() == 1 {
                let q0 = self.noise_qubit(qubits[0]);
                let key = OperationKey::new_single(gate, q0);
                if let Some(errors) = noise_model.get_single_qubit_errors(&key) {
                    for error in errors {
                        let kraus_ops = error.to_kraus();
                        let flat_ops = self.convert_kraus_ops(&kraus_ops);
                        self.state.apply_kraus(&flat_ops, qubits)?;
                    }
                }
            } else if qubits.len() == 2 {
                let q0 = self.noise_qubit(qubits[0]);
                let q1 = self.noise_qubit(qubits[1]);
                if let Ok(key) = OperationKey::new_double(gate, q0, q1)
                    && let Some(errors) = noise_model.get_two_qubit_errors(&key)
                {
                    for error in errors {
                        let kraus_ops = error.to_kraus();
                        let flat_ops = self.convert_kraus_ops(&kraus_ops);
                        self.state.apply_kraus(&flat_ops, qubits)?;
                    }
                }
            } else if qubits.len() == 3 {
                let q0 = self.noise_qubit(qubits[0]);
                let q1 = self.noise_qubit(qubits[1]);
                let q2 = self.noise_qubit(qubits[2]);
                if let Ok(_key) = OperationKey::new_triple(gate, q0, q1, q2) {
                    // Current noise model struct doesn't have `get_three_qubit_errors`.
                    // Ready for future extension without silently failing or panicking.
                }
            }
        }
        Ok(())
    }

    /// Applies the Pauli-X gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_x(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_x(q)?;
        self.apply_noise(StandardGate::X, &[q])?;
        Ok(())
    }

    /// Applies the Pauli-Y gate with optional noise.
    pub fn apply_y(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_y(q)?;
        self.apply_noise(StandardGate::Y, &[q])?;
        Ok(())
    }

    /// Applies the Pauli-Z gate with optional noise.
    pub fn apply_z(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_z(q)?;
        self.apply_noise(StandardGate::Z, &[q])?;
        Ok(())
    }

    /// Applies the Hadamard gate with optional noise.
    pub fn apply_h(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_h(q)?;
        self.apply_noise(StandardGate::H, &[q])?;
        Ok(())
    }

    /// Applies the general single-qubit unitary gate with optional noise.
    ///
    /// The unitary is defined as:
    /// ```text
    /// U(θ, φ, λ) = [[cos(θ/2), -e^(iλ)sin(θ/2)],
    ///              [e^(iφ)sin(θ/2), e^(i(φ+λ))cos(θ/2)]]
    /// ```
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle around the Bloch sphere.
    /// * `phi` - Azimuthal angle.
    /// * `lam` - Additional phase parameter.
    pub fn apply_u(&mut self, q: usize, theta: f64, phi: f64, lam: f64) -> Result<(), QisError> {
        self.state.apply_u(q, theta, phi, lam)?;
        self.apply_noise(StandardGate::U, &[q])?;
        Ok(())
    }

    /// Applies the phase gate P(θ) with optional noise.
    ///
    /// Adds a phase factor e^(iθ) to the |1⟩ state. Equivalent to RZ up to a global phase.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Phase angle in radians.
    pub fn apply_phase(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_phase(q, theta)?;
        self.apply_noise(StandardGate::Phase, &[q])?;
        Ok(())
    }

    /// Applies the S gate (√Z) with optional noise.
    ///
    /// A π/2 rotation around the Z-axis. Square root of the Pauli-Z gate.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_s(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_s(q)?;
        self.apply_noise(StandardGate::S, &[q])?;
        Ok(())
    }

    /// Applies the S† (S dagger) gate with optional noise.
    ///
    /// The Hermitian conjugate of the S gate (-π/2 Z rotation).
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_sdg(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_sdg(q)?;
        self.apply_noise(StandardGate::SDG, &[q])?;
        Ok(())
    }

    /// Applies the T gate (√S) with optional noise.
    ///
    /// A π/4 rotation around the Z-axis. Square root of the S gate.
    /// Essential for universal quantum computation.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_t(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_t(q)?;
        self.apply_noise(StandardGate::T, &[q])?;
        Ok(())
    }

    /// Applies the T† (T dagger) gate with optional noise.
    ///
    /// The Hermitian conjugate of the T gate (-π/4 Z rotation).
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_tdg(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_tdg(q)?;
        self.apply_noise(StandardGate::TDG, &[q])?;
        Ok(())
    }

    /// Applies a rotation around the X-axis with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_rx(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_rx(q, theta)?;
        self.apply_noise(StandardGate::RX, &[q])?;
        Ok(())
    }

    /// Applies a rotation around the Y-axis with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_ry(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_ry(q, theta)?;
        self.apply_noise(StandardGate::RY, &[q])?;
        Ok(())
    }

    /// Applies a rotation around the Z-axis with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_rz(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_rz(q, theta)?;
        self.apply_noise(StandardGate::RZ, &[q])?;
        Ok(())
    }

    /// Applies the global phase gate with optional noise.
    ///
    /// Multiplies the entire state by a phase factor e^(iθ).
    /// Note: Does not affect ideal measurement probabilities.
    ///
    /// # Arguments
    ///
    /// * `theta` - Phase angle in radians.
    pub fn apply_gphase(&mut self, theta: f64) -> Result<(), QisError> {
        self.state.apply_gphase(theta);
        self.apply_noise(StandardGate::GPhase, &[])?;
        Ok(())
    }

    /// Applies the X2P (SX, √X+) gate with optional noise.
    ///
    /// Rotates around the X-axis by +π/2. Equivalent to √X or SX gate.
    /// Two consecutive X2P gates equal a full X gate.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_x2p(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_x2p(q)?;
        self.apply_noise(StandardGate::X2P, &[q])?;
        Ok(())
    }

    /// Applies the X2M (SX†, √X-) gate with optional noise.
    ///
    /// Rotates around the X-axis by -π/2. The Hermitian conjugate of X2P.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_x2m(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_x2m(q)?;
        self.apply_noise(StandardGate::X2M, &[q])?;
        Ok(())
    }

    /// Applies the Y2P (√Y+) gate with optional noise.
    ///
    /// Rotates around the Y-axis by +π/2.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_y2p(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_y2p(q)?;
        self.apply_noise(StandardGate::Y2P, &[q])?;
        Ok(())
    }

    /// Applies the Y2M (√Y-) gate with optional noise.
    ///
    /// Rotates around the Y-axis by -π/2. The Hermitian conjugate of Y2P.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    pub fn apply_y2m(&mut self, q: usize) -> Result<(), QisError> {
        self.state.apply_y2m(q)?;
        self.apply_noise(StandardGate::Y2M, &[q])?;
        Ok(())
    }

    /// Applies an arbitrary rotation on the Bloch sphere with optional noise.
    ///
    /// Rotates by angle θ around the axis defined by angle φ in the X-Y plane.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    /// * `phi` - Azimuthal angle defining the rotation axis.
    pub fn apply_rxy(&mut self, q: usize, theta: f64, phi: f64) -> Result<(), QisError> {
        self.state.apply_rxy(q, theta, phi)?;
        self.apply_noise(StandardGate::RXY, &[q])?;
        Ok(())
    }

    /// Applies a positive half-pi single-qubit XY-plane rotation with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Phase angle parameter in radians.
    pub fn apply_xy2p(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_xy2p(q, theta)?;
        self.apply_noise(StandardGate::XY2P, &[q])?;
        Ok(())
    }

    /// Applies a negative half-pi single-qubit XY-plane rotation with optional noise.
    ///
    /// The Hermitian conjugate of XY2P.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Phase angle parameter in radians.
    pub fn apply_xy2m(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_xy2m(q, theta)?;
        self.apply_noise(StandardGate::XY2M, &[q])?;
        Ok(())
    }

    /// Applies the Controlled-Y (CY) gate with optional noise.
    ///
    /// Applies Y to the target qubit when the control qubit is |1⟩.
    ///
    /// # Arguments
    ///
    /// * `control` - Control qubit index.
    /// * `target` - Target qubit index.
    pub fn apply_cy(&mut self, control: usize, target: usize) -> Result<(), QisError> {
        self.state.apply_cy(control, target)?;
        self.apply_noise(StandardGate::CY, &[control, target])?;
        Ok(())
    }

    /// Applies the Controlled-X (CX/CNOT) gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `control` - Control qubit index.
    /// * `target` - Target qubit index.
    pub fn apply_cx(&mut self, control: usize, target: usize) -> Result<(), QisError> {
        self.state.apply_cx(control, target)?;
        self.apply_noise(StandardGate::CX, &[control, target])?;
        Ok(())
    }

    /// Applies the Controlled-Z (CZ) gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q0` - First qubit index (acts symmetrically).
    /// * `q1` - Second qubit index (acts symmetrically).
    pub fn apply_cz(&mut self, q0: usize, q1: usize) -> Result<(), QisError> {
        self.state.apply_cz(q0, q1)?;
        self.apply_noise(StandardGate::CZ, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRXX gate with optional noise.
    pub fn apply_pauli_rxx(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rxx(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRXX, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRXY gate with optional noise.
    pub fn apply_pauli_rxy(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rxy(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRXY, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRXZ gate with optional noise.
    pub fn apply_pauli_rxz(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rxz(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRXZ, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRYX gate with optional noise.
    pub fn apply_pauli_ryx(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_ryx(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRYX, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRYY gate with optional noise.
    pub fn apply_pauli_ryy(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_ryy(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRYY, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRYZ gate with optional noise.
    pub fn apply_pauli_ryz(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_ryz(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRYZ, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRZX gate with optional noise.
    pub fn apply_pauli_rzx(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rzx(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRZX, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRZY gate with optional noise.
    pub fn apply_pauli_rzy(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rzy(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRZY, &[q0, q1])?;
        Ok(())
    }

    /// Applies the PauliRZZ gate with optional noise.
    pub fn apply_pauli_rzz(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_pauli_rzz(q0, q1, theta)?;
        self.apply_noise(StandardGate::PauliRZZ, &[q0, q1])?;
        Ok(())
    }

    /// Legacy alias for [`DensityMatrixNoise::apply_pauli_rxx`].
    #[deprecated(
        since = "0.1.0-beta.7",
        note = "Use `DensityMatrixNoise::apply_pauli_rxx` instead"
    )]
    pub fn apply_rxx(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.apply_pauli_rxx(q0, q1, theta)
    }

    /// Legacy alias for [`DensityMatrixNoise::apply_pauli_ryy`].
    #[deprecated(
        since = "0.1.0-beta.7",
        note = "Use `DensityMatrixNoise::apply_pauli_ryy` instead"
    )]
    pub fn apply_ryy(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.apply_pauli_ryy(q0, q1, theta)
    }

    /// Legacy alias for [`DensityMatrixNoise::apply_pauli_rzz`].
    #[deprecated(
        since = "0.1.0-beta.7",
        note = "Use `DensityMatrixNoise::apply_pauli_rzz` instead"
    )]
    pub fn apply_rzz(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.apply_pauli_rzz(q0, q1, theta)
    }

    /// Legacy alias for [`DensityMatrixNoise::apply_pauli_rzx`].
    #[deprecated(
        since = "0.1.0-beta.7",
        note = "Use `DensityMatrixNoise::apply_pauli_rzx` instead"
    )]
    pub fn apply_rzx(&mut self, q0: usize, q1: usize, theta: f64) -> Result<(), QisError> {
        self.apply_pauli_rzx(q0, q1, theta)
    }

    /// Applies the XY gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_xy(&mut self, q: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_xy(q, theta)?;
        self.apply_noise(StandardGate::XY, &[q])?;
        Ok(())
    }

    /// Applies the Controlled-RX gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `control` - Control qubit index.
    /// * `target` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_crx(&mut self, control: usize, target: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_crx(control, target, theta)?;
        self.apply_noise(StandardGate::CRX, &[control, target])?;
        Ok(())
    }

    /// Applies the Controlled-RY gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `control` - Control qubit index.
    /// * `target` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_cry(&mut self, control: usize, target: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_cry(control, target, theta)?;
        self.apply_noise(StandardGate::CRY, &[control, target])?;
        Ok(())
    }

    /// Applies the Controlled-RZ gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `control` - Control qubit index.
    /// * `target` - Target qubit index.
    /// * `theta` - Rotation angle in radians.
    pub fn apply_crz(&mut self, control: usize, target: usize, theta: f64) -> Result<(), QisError> {
        self.state.apply_crz(control, target, theta)?;
        self.apply_noise(StandardGate::CRZ, &[control, target])?;
        Ok(())
    }

    /// Applies the fSim gate with optional noise.
    ///
    /// The fSim gate is a native two-qubit gate used in superconducting qubits.
    ///
    /// # Arguments
    ///
    /// * `q0` - First qubit index.
    /// * `q1` - Second qubit index.
    /// * `theta` - Swap angle in radians.
    /// * `phi` - Controlled-phase angle in radians.
    pub fn apply_fsim(
        &mut self,
        q0: usize,
        q1: usize,
        theta: f64,
        phi: f64,
    ) -> Result<(), QisError> {
        self.state.apply_fsim(q0, q1, theta, phi)?;
        self.apply_noise(StandardGate::FSIM, &[q0, q1])?;
        Ok(())
    }

    /// Applies an arbitrary unitary gate to the state.
    ///
    /// Note: No noise is applied for generic unitary gates as there is no
    /// associated [`StandardGate`] type. Use specific gate methods if noise
    /// modeling is required.
    ///
    /// # Arguments
    ///
    /// * `qs` - Qubit indices the gate acts on.
    /// * `mat` - Unitary matrix as a 2D array.
    pub fn apply_unitary_gate(
        &mut self,
        qs: &[usize],
        mat: &ndarray::Array2<Complex64>,
    ) -> Result<(), QisError> {
        self.state.apply_unitary_gate(qs, mat)?;
        Ok(())
    }

    /// Applies the SWAP gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `q0` - First qubit index.
    /// * `q1` - Second qubit index.
    pub fn apply_swap(&mut self, q0: usize, q1: usize) -> Result<(), QisError> {
        self.state.apply_swap(q0, q1)?;
        self.apply_noise(StandardGate::SWAP, &[q0, q1])?;
        Ok(())
    }

    /// Applies the Toffoli (CCX) gate with optional noise.
    ///
    /// # Arguments
    ///
    /// * `c1` - First control qubit index.
    /// * `c2` - Second control qubit index.
    /// * `t` - Target qubit index.
    pub fn apply_ccx(&mut self, c1: usize, c2: usize, t: usize) -> Result<(), QisError> {
        self.state.apply_ccx(c1, c2, t)?;
        self.apply_noise(StandardGate::CCX, &[c1, c2, t])?;
        Ok(())
    }

    /// Returns the ideal measurement probabilities without readout noise.
    ///
    /// Returns the diagonal elements of the density matrix (probabilities for each
    /// computational basis state), computed directly from the underlying density matrix.
    /// This does NOT include any readout error modeling.
    ///
    /// # Returns
    ///
    /// A vector of probabilities for all 2^n computational basis states, where n
    /// is the total number of qubits in the simulator.
    ///
    /// # Examples
    ///
    /// ```
    /// use cqlib_core::qis::DensityMatrixNoise;
    ///
    /// let mut sim = DensityMatrixNoise::new(2, None);
    /// sim.apply_h(0);
    /// sim.apply_cx(0, 1);
    ///
    /// let probs = sim.probabilities();
    /// // probs[0] = P(|00⟩), probs[1] = P(|01⟩), probs[2] = P(|10⟩), probs[3] = P(|11⟩)
    /// // For Bell state |Φ+⟩, P(|00⟩) ≈ 0.5 and P(|11⟩) ≈ 0.5
    /// ```
    pub fn probabilities(&self) -> Vec<f64> {
        self.state.probabilities()
    }

    /// Applies readout noise to the given probabilities.
    ///
    /// Modifies the provided probability distribution by applying the readout errors
    /// configured in the noise model for the specified qubits. If no readout errors
    /// are configured for a qubit, it is skipped.
    ///
    /// # Arguments
    ///
    /// * `probs` - Mutable reference to the probability vector to modify.
    /// * `qubits` - Noise-model qubit IDs paired with probability-array bit positions.
    fn apply_readout_noise(
        &self,
        probs: &mut Vec<f64>,
        qubits: impl IntoIterator<Item = (Qubit, usize)>,
    ) -> Result<(), QisError> {
        let Some(noise_model) = &self.noise_model else {
            return Ok(());
        };

        let mut next_probs = vec![0.0; probs.len()];
        for (qubit, position) in qubits {
            if position >= self.state.num_qubits {
                return Err(QisError::IndexOutOfBounds {
                    index: position,
                    max: self.state.num_qubits.saturating_sub(1),
                });
            }
            let Some(err) = noise_model.get_readout_error(&qubit) else {
                continue;
            };

            let p_0_given_1 = err.p_0_given_1;
            let p_1_given_0 = err.p_1_given_0;
            let p_0_given_0 = 1.0 - p_1_given_0;
            let p_1_given_1 = 1.0 - p_0_given_1;

            next_probs.fill(0.0);
            for (state, &p) in probs.iter().enumerate() {
                let bit = (state >> position) & 1;
                if bit == 0 {
                    next_probs[state] += p * p_0_given_0;
                    next_probs[state | (1 << position)] += p * p_1_given_0;
                } else {
                    next_probs[state] += p * p_1_given_1;
                    next_probs[state & !(1 << position)] += p * p_0_given_1;
                }
            }
            std::mem::swap(probs, &mut next_probs);
        }
        Ok(())
    }

    /// Computes measurement probabilities with readout error modeling.
    ///
    /// Returns the diagonal elements of the density matrix (probabilities for each
    /// computational basis state), modified by readout errors configured in the
    /// noise model for the specified qubits.
    ///
    /// # Arguments
    ///
    /// * `qubits` - Storage positions on which to apply readout errors, not circuit
    ///   qubit IDs. For a circuit-bound state, each position selects the noise
    ///   configured for `circuit.qubits()[position]`. Unbound states use identity IDs.
    ///
    /// # Returns
    ///
    /// A vector of probabilities for all 2^n computational basis states, where n
    /// is the total number of qubits in the simulator. The array retains storage
    /// order regardless of the order or number of selected positions. An empty
    /// selection returns the probabilities before readout noise.
    ///
    /// # Errors
    ///
    /// Returns [`QisError::IndexOutOfBounds`] for a position outside `0..num_qubits`,
    /// including when no noise model is configured.
    ///
    /// # Examples
    ///
    /// ```
    /// use cqlib_core::qis::DensityMatrixNoise;
    ///
    /// let mut sim = DensityMatrixNoise::new(2, None);
    /// sim.apply_h(0);
    /// sim.apply_cx(0, 1);
    ///
    /// let probs = sim.probabilities_with_readout(&[0, 1]);
    /// // probs[0] = P(|00⟩), probs[1] = P(|01⟩), probs[2] = P(|10⟩), probs[3] = P(|11⟩)
    /// // For Bell state |Φ+⟩, P(|00⟩) ≈ 0.5 and P(|11⟩) ≈ 0.5
    /// ```
    pub fn probabilities_with_readout(&self, qubits: &[usize]) -> Result<Vec<f64>, QisError> {
        for &position in qubits {
            if position >= self.state.num_qubits {
                return Err(QisError::IndexOutOfBounds {
                    index: position,
                    max: self.state.num_qubits.saturating_sub(1),
                });
            }
        }
        let mut probs = self.probabilities();
        self.apply_readout_noise(
            &mut probs,
            qubits
                .iter()
                .map(|&position| (self.noise_qubit(position), position)),
        )?;
        Ok(probs)
    }

    /// Returns the ideal marginal probability distribution selected by a circuit [`Measurement`].
    ///
    /// Gate noise already applied to the density matrix is included, but readout
    /// noise is not. Use [`probs_with_readout`](Self::probs_with_readout) when
    /// readout error modeling should affect the reported distribution.
    pub fn probs(&self, measurement: &Measurement) -> Result<HashMap<Outcome, f64>, QisError> {
        self.state.probs(measurement)
    }

    /// Returns the marginal probability distribution with readout noise applied.
    ///
    /// This preserves the existing simulator convention: [`probabilities`](Self::probabilities)
    /// and [`probs`](Self::probs) describe the noisy quantum state before readout
    /// error, while this method additionally applies readout errors configured
    /// for `measurement.qubits()`. These IDs select the noise entries, while
    /// the state's qubit mapping determines the affected probability-array bits.
    pub fn probs_with_readout(
        &self,
        measurement: &Measurement,
    ) -> Result<HashMap<Outcome, f64>, QisError> {
        let projection =
            super::resolve_measurement(measurement, &self.state.qubit_map, self.state.num_qubits)?;

        let mut probs = self.probabilities();
        self.apply_readout_noise(
            &mut probs,
            measurement
                .qubits()
                .iter()
                .copied()
                .zip(projection.qubits().iter().map(Qubit::index)),
        )?;
        let mut marginal = HashMap::new();
        for (basis, prob) in probs.into_iter().enumerate() {
            if prob == 0.0 {
                continue;
            }
            *marginal
                .entry(projection.project_basis(basis))
                .or_insert(0.0) += prob;
        }
        Ok(marginal)
    }

    /// Computes the expectation value of an observable.
    ///
    /// Calculates Tr(ρ * O) for the current noisy density matrix ρ and a given
    /// observable O. This delegates to the underlying [`DensityMatrix::expectation`]
    /// method.
    ///
    /// Note: This computes the expectation value of the noisy state, which includes
    /// the effects of gate noise but NOT readout noise (since readout noise only
    /// affects measurement probabilities, not the quantum state itself).
    ///
    /// # Arguments
    /// * `h` - The observable.
    ///
    /// # Returns
    /// The expectation value as a real number (f64), or a [`QisError`] if the
    /// qubit counts do not match.
    ///
    /// # Example
    /// ```rust
    /// use cqlib_core::qis::DensityMatrixNoise;
    /// use cqlib_core::qis::hamiltonian::Hamiltonian;
    /// use cqlib_core::qis::pauli::{Pauli, PauliString};
    ///
    /// let mut sim = DensityMatrixNoise::new(1, None);
    /// sim.apply_x(0);
    ///
    /// // Create Hamiltonian H = Z
    /// let mut ps = PauliString::new(1);
    /// ps.set_pauli(0, Pauli::Z);
    /// let h = Hamiltonian::from_pauli(ps);
    ///
    /// let exp = sim.expectation(&h).unwrap();
    /// // For |1⟩ state, ⟨Z⟩ = -1
    /// ```
    pub fn expectation(&self, h: &dyn crate::qis::observable::Observable) -> Result<f64, QisError> {
        self.state.expectation(h)
    }

    /// Measures `qubit` in the Z basis, collapsing the underlying density matrix.
    ///
    /// Returns `true` for outcome |1⟩ and `false` for outcome |0⟩.
    /// Noise is not applied to measurement operations.
    pub fn measure(&mut self, qubit: usize) -> Result<bool, QisError> {
        self.state.measure(qubit)
    }

    /// Resets `qubit` to the |0⟩ state.
    ///
    /// Reset is delegated to the underlying density matrix. Readout noise is not
    /// applied to reset.
    pub fn reset(&mut self, qubit: usize) -> Result<(), QisError> {
        self.state.reset(qubit)
    }

    /// Measures all qubits sequentially, returning a bit-packed [`Outcome`].
    ///
    /// Equivalent to calling `measure(q)` for each qubit `q` in order `0..num_qubits`.
    /// The density matrix is fully collapsed after this call.
    /// Use [`Outcome::is_one(q)`](crate::device::Outcome::is_one) to read qubit `q`'s result.
    pub fn measure_all(&mut self) -> Outcome {
        self.state.measure_all()
    }

    /// Samples `shots` independent measurement outcomes in parallel.
    ///
    /// Each Rayon worker thread reuses a single pre-allocated clone of the simulator
    /// (via an internal reset), avoiding per-shot heap allocation.
    /// Returns a [`Vec<Outcome>`] of bit-packed results.
    ///
    /// # Example
    /// ```rust
    /// use cqlib_core::qis::DensityMatrixNoise;
    ///
    /// let mut sim = DensityMatrixNoise::new(2, None);
    /// sim.apply_h(0).unwrap();
    /// sim.apply_cx(0, 1).unwrap(); // |Φ⁺⟩ Bell state (no noise)
    ///
    /// let shots = sim.sample_shots(200);
    /// // All outcomes must be |00⟩ or |11⟩
    /// assert!(shots.iter().all(|v| v.is_one(0) == v.is_one(1)));
    /// ```
    pub fn sample_shots(&self, shots: usize) -> Vec<Outcome> {
        self.sample_shots_with_seed(shots, None)
    }

    /// Samples the prepared density matrix with an optional seed. Like
    /// `sample_shots`, this does not apply readout noise.
    pub fn sample_shots_with_seed(&self, shots: usize, seed: Option<u64>) -> Vec<Outcome> {
        self.state.sample_shots_with_seed(shots, seed)
    }

    /// Samples the noisy quantum state using a circuit [`Measurement`] as the output contract.
    ///
    /// This method does not apply readout noise, matching [`sample_shots`](Self::sample_shots).
    /// Gate noise already applied to the underlying density matrix is included.
    pub fn sample(
        &self,
        measurement: &Measurement,
        shots: usize,
    ) -> Result<ExecutionResult, QisError> {
        self.sample_with_seed(measurement, shots, None)
    }

    /// Projects seeded full-state samples onto the requested measurement.
    pub fn sample_with_seed(
        &self,
        measurement: &Measurement,
        shots: usize,
        seed: Option<u64>,
    ) -> Result<ExecutionResult, QisError> {
        let projection =
            super::resolve_measurement(measurement, &self.state.qubit_map, self.state.num_qubits)?;

        let mut counts = HashMap::new();
        for full in self.sample_shots_with_seed(shots, seed) {
            *counts.entry(projection.project(&full)).or_insert(0usize) += 1;
        }

        Ok(ExecutionResult::from_counts(
            "density-matrix-noise-sample".to_string(),
            measurement.qubits().to_vec(),
            shots,
            measurement.width(),
            Some("density-matrix-noise".to_string()),
            counts,
        ))
    }
}

#[cfg(test)]
#[path = "density_matrix_noise_test.rs"]
mod density_matrix_noise_test;
