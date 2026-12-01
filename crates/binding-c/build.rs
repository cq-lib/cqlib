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

use std::env;

fn main() {
    let crate_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let major: u32 = env::var("CARGO_PKG_VERSION_MAJOR")
        .expect("CARGO_PKG_VERSION_MAJOR not set")
        .parse()
        .expect("CARGO_PKG_VERSION_MAJOR must be a u32");
    let minor: u32 = env::var("CARGO_PKG_VERSION_MINOR")
        .expect("CARGO_PKG_VERSION_MINOR not set")
        .parse()
        .expect("CARGO_PKG_VERSION_MINOR must be a u32");
    let patch: u32 = env::var("CARGO_PKG_VERSION_PATCH")
        .expect("CARGO_PKG_VERSION_PATCH not set")
        .parse()
        .expect("CARGO_PKG_VERSION_PATCH must be a u32");

    let after_include = format!(
        "#define CQLIB_VERSION_MAJOR {major}\n\
         #define CQLIB_VERSION_MINOR {minor}\n\
         #define CQLIB_VERSION_PATCH {patch}\n\n\
         #ifndef CQLIB_DEPRECATED\n\
         #  if defined(_MSC_VER)\n\
         #    define CQLIB_DEPRECATED(msg) __declspec(deprecated(msg))\n\
         #  elif defined(__GNUC__) || defined(__clang__)\n\
         #    define CQLIB_DEPRECATED(msg) __attribute__((__deprecated__(msg)))\n\
         #  else\n\
         #    define CQLIB_DEPRECATED(msg)\n\
         #  endif\n\
         #endif\n\n\
         /* Complex64 mirrors num_complex::Complex<f64> as interleaved\n\
          * (real, imag) double pairs. */\n\
         typedef struct Complex64 {{\n  double re;\n  double im;\n}} Complex64;\n"
    );

    let mut config = cbindgen::Config::default();
    config.function.deprecated_with_note = Some("CQLIB_DEPRECATED({})".into());

    cbindgen::Builder::new()
        .with_config(config)
        .with_crate(crate_dir)
        .with_language(cbindgen::Language::C)
        .with_include_guard("CQLIB_C_H")
        .with_cpp_compat(true)
        .include_item("CqlibStatus")
        // num_complex::Complex64 is referenced by QIS signatures but is not a
        // cbindgen-known type; define it alongside the CQLIB_VERSION_* macros.
        .with_after_include(after_include)
        .generate()
        .expect("Unable to generate bindings")
        .write_to_file("include/cqlib_c.h");
}
