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

#include <cassert>
#include <cstdio>

/* clang-format off */
#include "cqlib_c.h"
#include "cqlib_c.h"
/* clang-format on */

int main() {
    assert(cqlib_abi_version() == CQLIB_ABI_VERSION);
    assert(cqlib_version_string() != nullptr);

    CCircuit* qc = circuit_new(2);
    assert(qc != nullptr);
    assert(circuit_h(qc, 0) == CQLIB_STATUS_OK);
    assert(circuit_cx(qc, 0, 1) == CQLIB_STATUS_OK);
    assert(circuit_num_operations(qc) == 2);
    circuit_free(qc);

    std::printf("binding-c C++17 compatibility probe passed\n");
    return 0;
}
