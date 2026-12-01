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
use super::*;
use crate::circuit::{
    Circuit, CircuitParam, Instruction, Operation, Parameter, Qubit, StandardGate,
};
use crate::compile::device_planning::cost::{DevicePhysicalCost, MetricAvailability};
use crate::compile::test_utils::build_device_synthesis_context;
use crate::compile::transform::decompose::unitary::DeviceSynthesisPlacement;
use crate::compile::transform::decompose::unitary::TwoQubitSynthesisTarget;
use crate::compile::transform::native_quality::{
    NativeCriticalPathQuality, NativeQualityPolicy, NativeQualityVector,
};
use crate::device::Device;
use ndarray::Array2;
use ndarray::linalg::kron;

fn view(order: usize, operation: &Operation) -> OperationView<'_> {
    OperationView::new(
        order,
        operation,
        operation
            .params
            .iter()
            .map(|param| match param {
                CircuitParam::Fixed(value) => Parameter::from(*value),
                CircuitParam::Index(_) => unreachable!(),
            })
            .collect(),
    )
}

fn standard_op(gate: StandardGate, qubits: &[Qubit]) -> Operation {
    Operation {
        instruction: Instruction::Standard(gate),
        qubits: qubits.iter().copied().collect(),
        params: Default::default(),
        label: None,
    }
}

fn rotation_op(gate: StandardGate, qubits: &[Qubit], angle: f64) -> Operation {
    Operation {
        instruction: Instruction::Standard(gate),
        qubits: qubits.iter().copied().collect(),
        params: smallvec::smallvec![CircuitParam::Fixed(angle)],
        label: None,
    }
}

fn cx_config() -> TwoQubitBlockResynthesisConfig {
    TwoQubitBlockResynthesisConfig::normal(
        TwoQubitSynthesisTarget::from_standard_gates(
            vec![StandardGate::U],
            vec![StandardGate::CX],
            true,
        )
        .unwrap(),
    )
}

fn block(
    qubits: [Qubit; 2],
    matched_orders: Vec<usize>,
    matched_1q_count: usize,
    matched_2q_count: usize,
) -> TwoQubitNumericBlock {
    TwoQubitNumericBlock::maximal_closed_run(
        qubits,
        matched_orders,
        matched_1q_count,
        matched_2q_count,
        false,
    )
}

fn block_with_crossed(
    qubits: [Qubit; 2],
    matched_orders: Vec<usize>,
    crossed_orders: Vec<usize>,
) -> TwoQubitNumericBlock {
    let matched_2q_count = matched_orders.len();
    TwoQubitNumericBlock::dag_dependency_closed(
        qubits,
        matched_orders,
        crossed_orders,
        0,
        matched_2q_count,
        false,
    )
}

fn dag_block(qubits: [Qubit; 2], matched_orders: Vec<usize>) -> TwoQubitNumericBlock {
    let matched_2q_count = matched_orders.len();
    TwoQubitNumericBlock::dag_dependency_closed(
        qubits,
        matched_orders,
        vec![],
        0,
        matched_2q_count,
        false,
    )
}

#[test]
fn reversed_two_qubit_gate_uses_swap_conjugation() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let cx = StandardGate::CX.matrix(&[]).unwrap().into_owned();
    let swap = StandardGate::SWAP.matrix(&[]).unwrap().into_owned();
    let expected = swap.dot(&cx).dot(&swap);
    let op = standard_op(StandardGate::CX, &[q1, q0]);
    let ops = vec![view(0, &op)];

    assert_eq!(
        block_matrix(&block([q0, q1], vec![0], 0, 1), &ops).unwrap(),
        expected
    );
}

#[test]
fn single_qubit_expansion_respects_canonical_order() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let h = standard_op(StandardGate::H, &[q0]);
    let x = standard_op(StandardGate::X, &[q1]);
    let ops = vec![view(0, &h), view(1, &x)];
    let h_matrix = StandardGate::H.matrix(&[]).unwrap().into_owned();
    let x_matrix = StandardGate::X.matrix(&[]).unwrap().into_owned();
    let expected = kron(&h_matrix.view(), &x_matrix.view());

    assert_eq!(
        block_matrix(&block([q0, q1], vec![0, 1], 2, 0), &ops).unwrap(),
        expected
    );
}

#[test]
fn block_matrix_multiplies_operations_in_source_order() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let h = standard_op(StandardGate::H, &[q0]);
    let cx = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &h), view(1, &cx)];
    let h_matrix = StandardGate::H.matrix(&[]).unwrap().into_owned();
    let identity = Array2::eye(2);
    let expanded_h = kron(&h_matrix.view(), &identity.view());
    let expected = StandardGate::CX.matrix(&[]).unwrap().dot(&expanded_h);

    assert_eq!(
        block_matrix(&block([q0, q1], vec![0, 1], 1, 1), &ops).unwrap(),
        expected
    );
}

#[test]
fn select_patches_keeps_strictly_improving_non_overlapping_candidate() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &first), view(1, &second)];
    let blocks = vec![block([q0, q1], vec![0, 1], 0, 2)];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].matched_orders, vec![0, 1]);
    assert!(patches[0].replacement.is_empty());
}

#[test]
fn select_patches_deduplicates_identical_blocks_before_selection() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &first), view(1, &second)];
    let blocks = vec![
        block([q0, q1], vec![0, 1], 0, 2),
        block([q0, q1], vec![0, 1], 0, 2),
    ];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert_eq!(patches.len(), 1);
}

#[test]
fn select_patches_uses_non_overlapping_greedy_selection() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let third = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &first), view(1, &second), view(2, &third)];
    let blocks = vec![
        block([q0, q1], vec![0, 1], 0, 2),
        block([q0, q1], vec![1, 2], 0, 2),
    ];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].matched_orders, vec![0, 1]);
}

#[test]
fn select_patches_rejects_forged_noncommuting_source_crossing() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let crossed = standard_op(StandardGate::H, &[q0]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let third = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![
        view(0, &first),
        view(1, &crossed),
        view(2, &second),
        view(3, &third),
    ];
    let blocks = vec![block_with_crossed([q0, q1], vec![0, 2, 3], vec![1])];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert!(patches.is_empty());
}

#[test]
fn select_patches_accepts_when_replacement_commutes_with_disjoint_crossed_op() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let q2 = Qubit::new(2);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let crossed = standard_op(StandardGate::H, &[q2]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let third = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![
        view(0, &first),
        view(1, &crossed),
        view(2, &second),
        view(3, &third),
    ];
    let blocks = vec![block_with_crossed([q0, q1], vec![0, 2, 3], vec![1])];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].crossed_orders, vec![1]);
}

#[test]
fn select_patches_rejects_forged_crossing_over_hard_boundary() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let q2 = Qubit::new(2);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let mut boundary = standard_op(StandardGate::H, &[q2]);
    boundary.label = Some("boundary".into());
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &first), view(1, &boundary), view(2, &second)];
    let forged = block_with_crossed([q0, q1], vec![0, 2], vec![1]);
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    assert!(
        select_patches(vec![forged], &ops, &commutation, &config)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn certified_block_with_unmarked_pair_operation_is_structurally_rejected() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let operations = [
        standard_op(StandardGate::CX, &[q0, q1]),
        standard_op(StandardGate::H, &[q0]),
        standard_op(StandardGate::CX, &[q0, q1]),
    ];
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let forged =
        TwoQubitNumericBlock::dag_dependency_closed([q0, q1], vec![0, 2], vec![], 0, 2, false);
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    assert!(
        select_patches(vec![forged], &ops, &commutation, &config)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn patch_span_validation_accounts_for_synthesis_phase() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let first = standard_op(StandardGate::CX, &[q0, q1]);
    let second = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &first), view(1, &second)];
    let block = block([q0, q1], vec![0, 1], 0, 2);

    assert!(
        patch_preserves_relevant_span(&block, &ops, &[], 0.0).unwrap(),
        "identity replacement should preserve a CX inverse pair"
    );
    assert!(
        !patch_preserves_relevant_span(&block, &ops, &[], 0.25).unwrap(),
        "non-zero synthesis phase must be part of span validation"
    );
}

#[test]
fn patch_span_validation_rejects_too_many_relevant_qubits() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let mut operations = vec![
        standard_op(StandardGate::CX, &[q0, q1]),
        standard_op(StandardGate::CX, &[q0, q1]),
    ];
    let mut crossed = Vec::new();
    for index in 2..=6 {
        let order = operations.len();
        operations.push(standard_op(StandardGate::H, &[Qubit::new(index)]));
        crossed.push(order);
    }
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let block = block_with_crossed([q0, q1], vec![0, 1], crossed);

    assert!(!patch_preserves_relevant_span(&block, &ops, &[], 0.0).unwrap());
}

#[test]
fn certified_block_is_not_limited_by_test_oracle_qubit_cap() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let mut operations = vec![
        standard_op(StandardGate::CX, &[q0, q1]),
        standard_op(StandardGate::CX, &[q0, q1]),
    ];
    let mut crossed = Vec::new();
    for index in 2..=6 {
        let order = operations.len();
        operations.push(standard_op(StandardGate::H, &[Qubit::new(index)]));
        crossed.push(order);
    }
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let certified = block_with_crossed([q0, q1], vec![0, 1], crossed);
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    assert!(!patch_preserves_relevant_span(&certified, &ops, &[], 0.0).unwrap());
    let patches = select_patches(vec![certified], &ops, &commutation, &config).unwrap();
    assert_eq!(patches.len(), 1);
    assert!(patches[0].replacement.is_empty());
}

#[test]
fn generic_best_first_matches_eager_reference_and_prunes_matrix_synthesis() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let operations = [
        standard_op(StandardGate::CX, &[q0, q1]),
        standard_op(StandardGate::CX, &[q0, q1]),
        standard_op(StandardGate::CX, &[q0, q1]),
    ];
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());
    let eager = select_patches(
        vec![
            block([q0, q1], vec![0, 1], 0, 2),
            block([q0, q1], vec![1, 2], 0, 2),
        ],
        &ops,
        &commutation,
        &config,
    )
    .unwrap();
    let mut cache = TwoQubitSynthesisCache::default();
    let patches = select_patches_with_device_policy(
        vec![
            dag_block([q0, q1], vec![0, 1]),
            dag_block([q0, q1], vec![1, 2]),
        ],
        &ops,
        &commutation,
        &config,
        None,
        &mut cache,
        NativeQualityPolicy::EntanglerFirst,
    )
    .unwrap();

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].matched_orders, vec![0, 1]);
    assert_eq!(patches[0].matched_orders, eager[0].matched_orders);
    assert_eq!(patches[0].replacement, eager[0].replacement);
    assert_eq!(patches[0].after_cost, eager[0].after_cost);
    assert_eq!(cache.stats().selection.matrix_attempts, 1);
    assert_eq!(cache.stats().selection.lower_bound_pruned, 1);
}

#[test]
fn generic_best_first_prunes_full_validation_for_nonempty_replacement() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let operations = (0..6)
        .map(|_| standard_op(StandardGate::CX, &[q0, q1]))
        .collect::<Vec<_>>();
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());
    let eager = select_patches(
        vec![
            block([q0, q1], (0..5).collect(), 0, 5),
            block([q0, q1], (1..6).collect(), 0, 5),
        ],
        &ops,
        &commutation,
        &config,
    )
    .unwrap();
    let mut cache = TwoQubitSynthesisCache::default();
    let patches = select_patches_with_device_policy(
        vec![
            dag_block([q0, q1], (0..5).collect()),
            dag_block([q0, q1], (1..6).collect()),
        ],
        &ops,
        &commutation,
        &config,
        None,
        &mut cache,
        NativeQualityPolicy::EntanglerFirst,
    )
    .unwrap();

    assert_eq!(patches.len(), 1);
    assert!(!patches[0].replacement.is_empty());
    assert_eq!(patches[0].matched_orders, eager[0].matched_orders);
    assert_eq!(patches[0].replacement, eager[0].replacement);
    assert_eq!(cache.stats().selection.synthesis_attempts, 1);
    assert_eq!(cache.stats().selection.lower_bound_pruned, 1);
}

#[test]
fn analytic_bound_prunes_before_candidate_planning() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let operations = [
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.1),
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.1),
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.1),
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.1),
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.1),
        rotation_op(StandardGate::PauliRYY, &[q0, q1], 0.2),
        rotation_op(StandardGate::PauliRZZ, &[q0, q1], 0.3),
        rotation_op(StandardGate::PauliRXX, &[q0, q1], 0.15),
        rotation_op(StandardGate::PauliRYY, &[q0, q1], 0.1),
    ];
    let ops = operations
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let config = TwoQubitBlockResynthesisConfig::normal(TwoQubitSynthesisTarget::unconstrained());
    let commutation = CachedCommutation::new(config.commutation.clone());
    let mut cache = TwoQubitSynthesisCache::default();

    let patches = select_patches_with_device_policy(
        vec![
            dag_block([q0, q1], (0..5).collect()),
            dag_block([q0, q1], (4..9).collect()),
        ],
        &ops,
        &commutation,
        &config,
        None,
        &mut cache,
        NativeQualityPolicy::EntanglerFirst,
    )
    .unwrap();

    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].matched_orders, (0..5).collect::<Vec<_>>());
    assert_eq!(cache.stats().generic_entries, 1);
    assert_eq!(cache.stats().selection.synthesis_attempts, 1);
    assert_eq!(cache.stats().selection.lower_bound_pruned, 1);
}

#[test]
fn device_best_first_matches_eager_reference_and_prunes_full_validation() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let mut circuit = Circuit::new(2);
    for _ in 0..6 {
        circuit.cx(q0, q1).unwrap();
    }
    let ops = circuit
        .operations()
        .iter()
        .enumerate()
        .map(|(order, operation)| view(order, operation))
        .collect::<Vec<_>>();
    let device = Device::line("selector-best-first", 2)
        .unwrap()
        .with_native_gates(vec![
            Instruction::Standard(StandardGate::U),
            Instruction::Standard(StandardGate::CX),
        ])
        .unwrap();
    let context =
        build_device_synthesis_context(&device, &circuit, DeviceSynthesisPlacement::ExactPhysical)
            .unwrap();
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());
    let source_blocks = || vec![(0..5).collect::<Vec<_>>(), (1..6).collect::<Vec<_>>()];

    let mut eager_cache = TwoQubitSynthesisCache::default();
    eager_cache.ensure_namespace(&config, Some(&context));
    let eager = select_patches_with_device_policy(
        source_blocks()
            .into_iter()
            .map(|orders| block([q0, q1], orders, 0, 5))
            .collect(),
        &ops,
        &commutation,
        &config,
        Some(&context),
        &mut eager_cache,
        NativeQualityPolicy::EntanglerFirst,
    )
    .unwrap();

    let mut bounded_cache = TwoQubitSynthesisCache::default();
    bounded_cache.ensure_namespace(&config, Some(&context));
    let bounded = select_patches_with_device_policy(
        source_blocks()
            .into_iter()
            .map(|orders| dag_block([q0, q1], orders))
            .collect(),
        &ops,
        &commutation,
        &config,
        Some(&context),
        &mut bounded_cache,
        NativeQualityPolicy::EntanglerFirst,
    )
    .unwrap();

    assert_eq!(bounded.len(), 1);
    assert_eq!(bounded[0].matched_orders, eager[0].matched_orders);
    assert_eq!(bounded[0].replacement, eager[0].replacement);
    assert_eq!(bounded[0].after_cost, eager[0].after_cost);
    assert_eq!(
        bounded[0]
            .device_after_cost
            .unwrap()
            .compare(eager[0].device_after_cost.unwrap()),
        std::cmp::Ordering::Equal
    );
    assert_eq!(bounded_cache.stats().selection.synthesis_attempts, 1);
    assert_eq!(bounded_cache.stats().selection.lower_bound_pruned, 1);
    assert_eq!(eager_cache.stats().selection.synthesis_attempts, 2);

    let mut balanced_eager_cache = TwoQubitSynthesisCache::default();
    balanced_eager_cache.ensure_namespace(&config, Some(&context));
    let balanced_eager = select_patches_with_device_policy(
        source_blocks()
            .into_iter()
            .map(|orders| block([q0, q1], orders, 0, 5))
            .collect(),
        &ops,
        &commutation,
        &config,
        Some(&context),
        &mut balanced_eager_cache,
        NativeQualityPolicy::BalancedDepth,
    )
    .unwrap();
    let mut balanced_bounded_cache = TwoQubitSynthesisCache::default();
    balanced_bounded_cache.ensure_namespace(&config, Some(&context));
    let balanced_bounded = select_patches_with_device_policy(
        source_blocks()
            .into_iter()
            .map(|orders| dag_block([q0, q1], orders))
            .collect(),
        &ops,
        &commutation,
        &config,
        Some(&context),
        &mut balanced_bounded_cache,
        NativeQualityPolicy::BalancedDepth,
    )
    .unwrap();

    assert_eq!(balanced_bounded.len(), balanced_eager.len());
    assert_eq!(
        balanced_bounded[0].matched_orders,
        balanced_eager[0].matched_orders
    );
    assert_eq!(
        balanced_bounded[0].replacement,
        balanced_eager[0].replacement
    );
    assert_eq!(
        balanced_bounded_cache.stats().selection.lower_bound_pruned,
        0
    );
    assert_eq!(
        balanced_bounded_cache.stats().selection.synthesis_attempts,
        balanced_eager_cache.stats().selection.synthesis_attempts
    );
}

#[test]
fn replacement_validation_rejects_out_of_pair_qubits_and_non_finite_phase() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let q2 = Qubit::new(2);
    let block = dag_block([q0, q1], vec![0, 1]);
    let replacement = vec![ValueOperation {
        instruction: ValueInstruction::from_instruction(Instruction::Standard(StandardGate::H)),
        qubits: smallvec::smallvec![q2],
        params: Default::default(),
        label: None,
    }];

    assert!(!replacement_respects_block(&block, &replacement, 0.0));
    assert!(!replacement_respects_block(&block, &[], f64::NAN));
}

#[test]
fn select_patches_rejects_single_cx_without_cost_improvement() {
    let q0 = Qubit::new(0);
    let q1 = Qubit::new(1);
    let cx = standard_op(StandardGate::CX, &[q0, q1]);
    let ops = vec![view(0, &cx)];
    let blocks = vec![block([q0, q1], vec![0], 0, 1)];
    let config = cx_config();
    let commutation = CachedCommutation::new(config.commutation.clone());

    let patches = select_patches(blocks, &ops, &commutation, &config).unwrap();

    assert!(patches.is_empty());
}

fn priority_test_patch(
    policy: NativeQualityPolicy,
    two_qubit_ops: u32,
    two_qubit_depth: u32,
    total_depth: u32,
    total_ops: u32,
    critical_path_1q: u32,
) -> BlockPatch {
    let physical = DevicePhysicalCost {
        native_two_qubit_ops: two_qubit_ops,
        native_two_qubit_depth: two_qubit_depth,
        error: MetricAvailability::Disabled,
        total_native_depth: total_depth,
        native_total_ops: total_ops,
        duration: MetricAvailability::Disabled,
        makespan: MetricAvailability::Disabled,
    };
    BlockPatch {
        first_order: 0,
        matched_orders: vec![0],
        crossed_orders: Vec::new(),
        replacement: Vec::new(),
        before_cost: ResynthesisCost {
            lowered_two_qubit_ops: 10,
            ..Default::default()
        },
        after_cost: ResynthesisCost {
            lowered_two_qubit_ops: two_qubit_ops as usize,
            lowered_depth: total_depth as usize,
            lowered_total_ops: total_ops as usize,
            ..Default::default()
        },
        device_after_cost: Some(physical),
        device_after_quality: Some(NativeQualityVector {
            physical,
            critical_path: NativeCriticalPathQuality {
                one_qubit_ops: critical_path_1q,
                longest_one_qubit_run: 1,
            },
        }),
        quality_policy: policy,
        synthesis_phase: 0.0,
        selection_rank: 0,
    }
}

#[test]
fn patch_priority_uses_the_native_quality_policy() {
    let legacy_entangler =
        priority_test_patch(NativeQualityPolicy::EntanglerFirst, 8, 8, 100, 120, 80);
    let legacy_balanced = priority_test_patch(NativeQualityPolicy::EntanglerFirst, 9, 9, 20, 30, 8);
    assert_eq!(
        compare_patches(&legacy_entangler, &legacy_balanced),
        Ordering::Less
    );

    let balanced_entangler =
        priority_test_patch(NativeQualityPolicy::BalancedDepth, 8, 8, 100, 120, 80);
    let balanced_candidate =
        priority_test_patch(NativeQualityPolicy::BalancedDepth, 9, 9, 20, 30, 8);
    assert_eq!(
        compare_patches(&balanced_entangler, &balanced_candidate),
        Ordering::Greater
    );
}

#[test]
fn local_cleanup_cost_reversal_keeps_original() {
    let q = [Qubit::new(0), Qubit::new(1)];
    let operations = [
        standard_op(StandardGate::CX, &q),
        standard_op(StandardGate::H, &[q[1]]),
        standard_op(StandardGate::H, &[q[0]]),
    ];
    let ops = operations
        .iter()
        .enumerate()
        .map(|(i, op)| view(i, op))
        .collect::<Vec<_>>();
    let config = TwoQubitBlockResynthesisConfig::normal(
        TwoQubitSynthesisTarget::from_standard_gates(
            vec![StandardGate::RZ, StandardGate::X2P],
            vec![StandardGate::CZ],
            true,
        )
        .unwrap(),
    );
    let commutation = CachedCommutation::new(config.commutation.clone());
    let patches = select_patches(
        vec![block(q, vec![0, 1, 2], 2, 1)],
        &ops,
        &commutation,
        &config,
    )
    .unwrap();
    assert!(patches.is_empty(), "{patches:?}");
}

#[test]
fn local_cleanup_pruning_matches_eager_selection_with_cold_warm_and_full_caches() {
    for entangler in [
        StandardGate::CZ,
        StandardGate::CX,
        StandardGate::PauliRXX,
        StandardGate::PauliRZZ,
    ] {
        for seed in 0..4 {
            let q = if seed % 2 == 0 {
                [Qubit::new(0), Qubit::new(1)]
            } else {
                [Qubit::new(1), Qubit::new(0)]
            };
            let mut operations = Vec::new();
            for i in 0..10 {
                operations.push(rotation_op(
                    StandardGate::RX,
                    &[q[i % 2]],
                    0.13 * (seed + i) as f64,
                ));
                operations.push(
                    if matches!(entangler, StandardGate::PauliRXX | StandardGate::PauliRZZ) {
                        rotation_op(entangler, &q, if i % 3 == 0 { 0.0 } else { 0.27 })
                    } else {
                        standard_op(entangler, &q)
                    },
                );
            }
            let ops = operations
                .iter()
                .enumerate()
                .map(|(i, op)| view(i, op))
                .collect::<Vec<_>>();
            let target = TwoQubitSynthesisTarget::from_standard_gates(
                if matches!(entangler, StandardGate::PauliRXX | StandardGate::PauliRZZ) {
                    vec![StandardGate::RX, StandardGate::RY]
                } else {
                    vec![StandardGate::RZ, StandardGate::X2P]
                },
                vec![entangler],
                true,
            )
            .unwrap();
            let config = TwoQubitBlockResynthesisConfig::enhanced(target);
            let commutation = CachedCommutation::new(config.commutation.clone());
            let blocks = (0..7)
                .map(|i| {
                    TwoQubitNumericBlock::dag_dependency_closed(
                        q,
                        (i * 2..i * 2 + 8).collect(),
                        vec![],
                        4,
                        4,
                        false,
                    )
                })
                .collect::<Vec<_>>();
            let eager = select_patches(
                (0..7)
                    .map(|i| block(q, (i * 2..i * 2 + 8).collect(), 4, 4))
                    .collect(),
                &ops,
                &commutation,
                &config,
            )
            .unwrap();
            assert!(!eager.is_empty(), "entangler={entangler:?}, seed={seed}");
            for budget in [0, 1, 4096] {
                let mut cache = TwoQubitSynthesisCache::new(budget);
                cache.ensure_namespace(&config, None);
                for _ in 0..2 {
                    let actual = select_patches_with_device_policy(
                        blocks.clone(),
                        &ops,
                        &commutation,
                        &config,
                        None,
                        &mut cache,
                        NativeQualityPolicy::EntanglerFirst,
                    )
                    .unwrap();
                    assert_eq!(actual.len(), eager.len());
                    for (a, b) in actual.iter().zip(&eager) {
                        assert_eq!(a.matched_orders, b.matched_orders);
                        assert_eq!(a.replacement, b.replacement);
                        assert_eq!(a.before_cost, b.before_cost);
                        assert_eq!(a.after_cost, b.after_cost);
                        assert_eq!(a.synthesis_phase.to_bits(), b.synthesis_phase.to_bits());
                    }
                }
            }
        }
    }
}
