# C Binding for Cqlib

This crate exposes a pure **C11 ABI** (with standard `extern "C"` C++ header compatibility) for `cqlib-core`. It covers circuit construction, symbolic parameters, custom unitary and circuit gates (`CUnitaryGate` / `CCircuitGate`), IR conversion (QCIS / QASM2 / QASM3), device / topology / layout / noise models, quantum simulators (statevector, density matrix, stabilizer), fermionic & checked Pauli algebra, compilation workflows and resource policies, visualization, and error mitigation (ZNE, virtual distillation, and context-aware callbacks).

## Build

```bash
cargo build --locked -p binding-c --release
```

The C SDK version in the `v2.0.0` release is `0.1.0`. Choose the `cqlib-c-0.1.0-*` archive for your platform from the [release downloads](https://github.com/cq-lib/cqlib/releases).

The C header is auto-generated at `crates/binding-c/include/cqlib_c.h` with standard include guards, `extern "C"` wrappers, `CQLIB_VERSION_MAJOR/MINOR/PATCH`, `CQLIB_ABI_VERSION`, and the `CQLIB_DEPRECATED(msg)` portability macro (used on deprecated legacy aliases such as `circuit_r{xx,yy,zx,zz}[_param]` and `*_apply_r{xx,yy,zx,zz}`, which forward to the canonical 9-gate `*_pauli_r*` family).

### Linking with CMake (Recommended for C SDK consumers)

Pre-built C SDK archives ship `lib/cmake/cqlib/cqlibConfig.cmake` exporting `cqlib::shared` and `cqlib::static`:

```cmake
find_package(cqlib CONFIG REQUIRED)
target_link_libraries(my_app PRIVATE cqlib::shared) # or cqlib::static
```

Pass `-DCMAKE_PREFIX_PATH=/path/to/cqlib-c-sdk` when configuring CMake. See [`tools/c-sdk/README.md`](../../tools/c-sdk/README.md) for the official supported platform matrix (Windows MSVC, Linux manylinux_2_28, macOS 11+).

### Linking on macOS / Linux (from source)

```bash
cargo build --locked -p binding-c --release

cc -std=c11 -I crates/binding-c/include \
    crates/binding-c/examples/main.c \
    -L target/release -lbinding_c \
    -Wl,-rpath,"$(pwd)/target/release" \
    -o demo
```

### Linking with MinGW gcc (optional development setup)

Official C SDK releases target Windows MSVC (`x86_64-pc-windows-msvc`). For local MinGW development, build the `gnu` target and list source files **before** `-l` libraries:

```bash
cargo build --locked -p binding-c --release --target x86_64-pc-windows-gnu

gcc -std=c11 -I crates/binding-c/include \
    crates/binding-c/examples/main.c \
    -L target/x86_64-pc-windows-gnu/release \
    -lbinding_c -lntdll -lws2_32 -lbcrypt -luserenv -ladvapi32 \
    -o demo
```

At runtime, ensure `binding_c.dll` is next to the executable or on `PATH`.

## Usage

```c
#include <cqlib_c.h>
#include <stdio.h>

int main(void) {
    /* Bell state circuit */
    CCircuit *qc = circuit_new(2);
    circuit_h(qc, 0);
    circuit_cx(qc, 0, 1);

    /* Exact simulation */
    CStatevector *sv = statevector_from_circuit(qc);
    double probs[4];
    statevector_probabilities(sv, probs, 4);   /* 0.5, 0, 0, 0.5 */

    statevector_free(sv);
    circuit_free(qc);
    return 0;
}
```

## Documentation

The full API manual lives in [`docs/api/en/c/`](../../docs/api/en/c/0_overview.md) (Chinese: [`docs/api/cn/c/`](../../docs/api/cn/c/0_overview.md)) and mirrors the Python manual's structure: per-function signatures, parameters, return values, error codes, and examples for every module.

## Return Values, Error Diagnostics, and Version Info

Integer-returning functions use `CqlibStatus` (`0` for success, negative values for failure):

| Enum Constant | Value | Meaning |
| --- | --- | --- |
| `CQLIB_STATUS_OK` | `0` | Success |
| `CQLIB_STATUS_NULL_PTR` | `-1` | Null pointer or invalid C string |
| `CQLIB_STATUS_QUBIT_OUT_OF_BOUNDS` | `-2` | Qubit index out of bounds |
| `CQLIB_STATUS_CIRCUIT_ERROR` | `-3` | Circuit / structural error |
| `CQLIB_STATUS_PARSE_ERROR` | `-4` | Parse error (unknown gate name, malformed IR, ...) |
| `CQLIB_STATUS_IO_ERROR` | `-5` | IO error |
| `CQLIB_STATUS_COMPILER_ERROR` | `-6` | Compiler error |
| `CQLIB_STATUS_SIMULATION_ERROR` | `-7` | Simulation error (non-Clifford gate, not run, ...) |
| `CQLIB_STATUS_INVALID_PARAM` | `-8` | Invalid parameter (bad probability, buffer too small, ...) |

Pointer-returning functions use `NULL` for errors. `param_evaluate` returns `NaN` when the bindings string is invalid or a symbol is unbound.

Thread-local (`errno`-style) error diagnostics and version queries:

- `cqlib_last_error_code()` / `cqlib_last_error_message()` — inspect the last error recorded on the current thread (message is a borrowed pointer, **do not free**; successful calls do not clear prior errors).
- `cqlib_clear_error()` — reset the current thread's error state.
- `cqlib_status_string(status)` — static human-readable description for a status code (**do not free**).
- `cqlib_version_string()` / `cqlib_abi_version()` — runtime package version and ABI version (`CQLIB_ABI_VERSION`).

## Tests

### Rust FFI integration tests

Rust integration tests are grouped into 7 domain suites under `crates/binding-c/tests/` (`core`, `circuit`, `compile`, `device`, `qis`, `ir_visualization`, `parity`):

```bash
cargo test --locked -p binding-c
# Run a single domain suite or filter by module name:
cargo test --locked -p binding-c --test circuit
cargo test --locked -p binding-c --test core error_version_test
```

### Pure C11 & C++17 consumer tests

C11 tests (plus a minimal C++17 header-compatibility probe) live under `crates/binding-c/tests/c/<domain>/`. Run both the staged SDK smoke suite (static + shared) and the full C/C++ suite via:

```bash
python tools/ci.py ctest
```

## Checked sparse algebra

The `fermionic_op_*`, `jordan_wigner_*`, and checked `hamiltonian_*` functions expose fermionic products, excitation generators and sparse Pauli arithmetic. They return a status code and deliver independent objects through output pointers; errors leave outputs unchanged. See [Fermionic algebra](../../docs/api/en/c/3_qis/10_fermion.md) and [Hamiltonian](../../docs/api/en/c/3_qis/7_hamiltonian.md).
