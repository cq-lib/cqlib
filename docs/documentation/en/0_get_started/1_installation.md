# Cqlib Installation and Environment Setup

This guide covers installing Cqlib 2.0, migrating from 1.x, and setting up a source build.

Before installing Cqlib, ensure that the environment meets the following conditions:

- Use 64-bit CPython 3.11–3.15 with the GIL enabled.
- Prebuilt wheels cover Linux (glibc 2.28+, x86_64 and aarch64), macOS 11+ (x86_64 and arm64), and Windows x86_64.

---

## Option A: quick installation with `pip` (recommended)

`pip` installs a prebuilt wheel when a compatible one is available. If `pip` selects the source distribution, you need a local Rust toolchain.

### Step 1: create and activate a virtual environment

Create a virtual environment.

```bash
python -m venv cqlib-env
```

Activate it on Linux or macOS.

```bash
source cqlib-env/bin/activate
```

Activate it in Windows PowerShell.

```powershell
.\cqlib-env\Scripts\Activate.ps1
```

### Step 2: one-step installation with `pip`

```bash
python -m pip install "cqlib>=2.0.0"
```

### Step 3: verify the installation

Import Cqlib and confirm that it prints `2.0.0` or a later version.

```bash
python -c "import cqlib; print(cqlib.__version__)"
```

## Migrate from Cqlib 1.x

Install 2.0 in a fresh CPython 3.11+ virtual environment before migrating your project. If you still need to run the old project, keep `cqlib==1.3.11` in its original environment along with its pinned dependencies.

| 1.x usage | 2.0 usage |
| --- | --- |
| `cqlib.circuits.Circuit` | `from cqlib import Circuit` or `from cqlib.circuit import Circuit` |
| `cqlib.utils.QasmToQcis`, `QcisToQasm` | Read and export circuits with `cqlib.ir.qasm2`, `qasm3`, and `qcis` |
| `cqlib.simulator.StatevectorSimulator` | Simulate with `cqlib.qis.Statevector.from_circuit(circuit)` and use `probabilities()` to inspect the results |

To convert an existing OpenQASM 2 file, load it as a `Circuit` and then export QCIS.

```python
from cqlib.ir import qasm2, qcis

circuit = qasm2.load("circuit.qasm")
print(qcis.dumps(circuit))
```

Check that the target format supports the gates and instructions you use. See the [IR conversion workflow](../1_cqlib/1_ir/4_conversion_workflow.md).

---

## Option B: build from source (for developers)

To take part in the development of Cqlib, or to use the latest features that have not yet been released, build from source with the following method.

> Applies to: customized development, code contributions or the latest features.
> Note: this option requires a local compilation environment.

### Step 1: set up the compilation toolchain

Before building, install the following required components according to the operating system:

- Install the Rust toolchain (Stable 1.89+):

  - Windows: visit the official website: https://www.rust-lang.org/tools/install to download and run the installer.
  - Linux/macOS: run `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`

- Install a C compiler:
  - Windows: install the Visual Studio Build Tools and select "Desktop development with C++".
  - Linux: install `build-essential` (Ubuntu/Debian) or `base-devel` (Arch).
  - macOS: run `xcode-select --install` in the terminal.

After installation completes, verify with the following commands:

```bash
rustc --version
cargo --version
```
If the version numbers are printed correctly, Rust was installed successfully.

### Step 2: obtain the source code

Clone the repository from GitHub.

```bash
git clone https://github.com/cq-lib/cqlib.git
cd cqlib
```

### Step 3: build and install the Python bindings

Activate the virtual environment you created earlier, then build and install the Python bindings with `maturin`.

```bash
# 1. install the build tools
python -m pip install "maturin>=1.10,<2.0"

# 2. compile and install into the current environment
# the --release flag ensures the best runtime performance
maturin develop --release --locked -m crates/binding-python/Cargo.toml
```
This command installs the locally built version into the current virtual environment.

### Step 4: build the Rust core and the C interface (optional)

```bash
# build the core library
cargo build --release --locked -p cqlib-core

# build the C interface ABI (optional)
cargo build --release --locked -p binding-c
```

---

## Optional module: install the Tianyan quantum cloud platform client

To submit local circuits to the Tianyan quantum cloud platform for execution, install `cqlib-tianyan` as well. This module is independent of the Cqlib core package and is responsible for platform authentication, backend queries, task submission, task polling and result parsing.

```bash
pip install cqlib-tianyan
```

After installation, verify it as follows:

```python
from cqlib_tianyan import TianyanPlatform
print(TianyanPlatform)
```

`cqlib-tianyan` is usually used together with `cqlib`: build circuits with `cqlib.circuit`, export QCIS with `cqlib.ir.qcis`, and finally submit to a cloud backend through `cqlib_tianyan`.

---

## Next steps

After installation, the following content is recommended for further reading:

- [Quickstart](2_quickstart.md): the first quantum circuit, from "0" to "1"
- [Quantum Circuit](../1_cqlib/0_circuit/0_overview.md): learn about the basic module for describing quantum programs in Cqlib.
- [Quantum gates and instructions](../1_cqlib/0_circuit/1_gates.md): learn about built-in gates, custom gates, composite gates and non-unitary instructions.
- [Tianyan quantum cloud platform client](../1_cqlib/7_tianyan/0_overview.md): learn about cloud backend access, task submission and result retrieval.
