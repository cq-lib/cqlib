# Cqlib 安装与环境配置

本指南介绍如何安装 Cqlib 2.0、从 1.x 迁移以及配置源码构建环境。

在安装 Cqlib 之前，请确保您的计算机环境满足以下条件：

- Python 环境为启用 GIL 的 64 位 CPython 3.11–3.15。
- 预编译 wheel 支持 Linux（glibc 2.28+，x86_64 和 aarch64）、macOS 11+（x86_64 和 arm64）以及 Windows x86_64。

---

## 方式 A：通过 `pip` 快速安装（推荐）

有兼容 wheel 时，`pip` 会直接安装预编译包。如果 `pip` 选择源码包，则需要本地 Rust 工具链。

### 第一步：创建并激活虚拟环境

先创建虚拟环境。

```bash
python -m venv cqlib-env
```

在 Linux 或 macOS 上激活。

```bash
source cqlib-env/bin/activate
```

在 Windows PowerShell 中激活。

```powershell
.\cqlib-env\Scripts\Activate.ps1
```

### 第二步：`pip` 一键安装

```bash
python -m pip install "cqlib>=2.0.0"
```

### 第三步：安装验证

导入 Cqlib 并确认版本为 `2.0.0` 或更新的版本。

```bash
python -c "import cqlib; print(cqlib.__version__)"
```

## 从 Cqlib 1.x 迁移

先在新的 CPython 3.11+ 虚拟环境里安装 2.0，再逐项迁移旧项目。需要继续运行旧项目时，可在原环境中保留 `cqlib==1.3.11`，并沿用项目锁定的依赖。

| 1.x 用法 | 2.0 用法 |
| --- | --- |
| `cqlib.circuits.Circuit` | `from cqlib import Circuit` 或 `from cqlib.circuit import Circuit` |
| `cqlib.utils.QasmToQcis`、`QcisToQasm` | 使用 `cqlib.ir.qasm2`、`qasm3` 和 `qcis` 读取及导出线路 |
| `cqlib.simulator.StatevectorSimulator` | 使用 `cqlib.qis.Statevector.from_circuit(circuit)` 模拟，并通过 `probabilities()` 查看概率 |

例如，转换已有的 OpenQASM 2 文件时，可以先解析为 `Circuit`，再导出 QCIS。

```python
from cqlib.ir import qasm2, qcis

circuit = qasm2.load("circuit.qasm")
print(qcis.dumps(circuit))
```

导出前请检查目标格式支持的门和指令。参见 [IR 转换工作流](../1_cqlib/1_ir/4_conversion_workflow.md)。

---

## 方式 B：从源码构建（面向开发者）

如果您希望参与 Cqlib 的开发，或使用尚未发布的最新功能，可以使用下列方法从源码构建。

> 适用场景：定制化开发、贡献代码或使用最新特性。
> 注意事项：此方式要求本地具备编译环境。

### 第一步：配置编译链工具

在构建前，请根据您的操作系统安装以下必要组件：

- 安装 Rust 工具链（Stable 1.89+）：

  - Windows：访问官方网站： https://www.rust-lang.org/tools/install 下载并运行安装程序。
  - Linux/macOS：执行 `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`

- 安装 C 编译器：
  - Windows：安装 Visual Studio 生成工具，并勾选“使用 C++ 的桌面开发”。
  - Linux：安装 `build-essential`（Ubuntu/Debian）或 `base-devel`（Arch）。
  - macOS：终端执行 `xcode-select --install`。

安装完成后，可通过以下命令验证：

```bash
rustc --version
cargo --version
```
如果能够正确输出版本号，则说明 Rust 安装成功。

### 第二步：获取源代码

从 GitHub 克隆仓库到本地。

```bash
git clone https://github.com/cq-lib/cqlib.git
cd cqlib
```

### 第三步：编译并安装 Python 绑定

激活前面创建的虚拟环境，再用 `maturin` 编译并安装 Python 绑定。

```bash
# 1. 安装构建工具
python -m pip install "maturin>=1.10,<2.0"

# 2. 编译并安装到当前环境
# --release 参数可确保获得最佳运行性能
maturin develop --release --locked -m crates/binding-python/Cargo.toml
```
该命令将在当前虚拟环境中安装本地构建版本。

### 第四步：构建 Rust 核心与 C 接口（可选）

```bash
# 构建核心库
cargo build --release --locked -p cqlib-core

# 构建 C 接口 ABI（可选）
cargo build --release --locked -p binding-c
```

---

## 可选模块：安装天衍量子云平台客户端

如果需要将本地线路提交到天衍量子云平台执行，还需要安装 `cqlib-tianyan`。该模块独立于 Cqlib 核心包，主要负责平台认证、后端查询、任务提交、任务轮询和结果解析。

```bash
pip install cqlib-tianyan
```

安装后可通过以下方式验证：

```python
from cqlib_tianyan import TianyanPlatform
print(TianyanPlatform)
```

`cqlib-tianyan` 通常与 `cqlib` 配合使用：先用 `cqlib.circuit` 构建线路，再用 `cqlib.ir.qcis` 导出 QCIS，最后通过 `cqlib_tianyan` 提交到云端后端。

---

## 下一步

安装完成后，建议继续阅读以下内容：

- [快速开始](2_quickstart.md)：从“0”到“1”的第一个量子线路
- [量子线路](../1_cqlib/0_circuit/0_overview.md)：了解 Cqlib 中描述量子程序的基础模块。
- [量子门与指令](../1_cqlib/0_circuit/1_gates.md)：了解内置门、自定义门、复合门和非酉指令。
- [天衍量子云平台客户端](../1_cqlib/7_tianyan/0_overview.md)：了解云端后端接入、任务提交和结果获取流程。
