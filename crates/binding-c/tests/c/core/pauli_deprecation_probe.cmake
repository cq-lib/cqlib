# CTest script verifying CQLIB_DEPRECATED diagnostics in C11 and C++17.
#
# The probe is compiled through a nested CMake project (not by invoking the
# compiler directly) so that the toolchain environment is set up exactly as
# for the parent build: MSVC system include paths under Visual Studio
# generators, the macOS SDK sysroot, cross toolchains, etc.
#
# Required -D variables:
#   COMPILER            - C or C++ compiler executable
#   COMPILER_ID         - CMake compiler ID (GNU, Clang, AppleClang, MSVC, ...)
#   COMPILER_SIMULATE_ID - Optional CMake simulate ID (MSVC for clang-cl)
#   LANG                - C or CXX
#   HEADER_DIR          - directory containing cqlib_c.h
#   PROBE_SRC           - path to pauli_deprecation_probe.c.in
#   WORK_DIR            - scratch directory inside the build tree
# Optional -D variables (forwarded from the parent build):
#   GENERATOR, GENERATOR_PLATFORM, GENERATOR_TOOLSET, MAKE_PROGRAM,
#   OSX_SYSROOT, OSX_ARCHITECTURES, BUILD_CONFIG

set(is_msvc_driver FALSE)
if(COMPILER_ID STREQUAL "MSVC" OR COMPILER_SIMULATE_ID STREQUAL "MSVC")
    set(is_msvc_driver TRUE)
endif()

if(LANG STREQUAL "CXX")
    set(ext "cpp")
    set(std_prop "CXX_STANDARD 17")
else()
    set(ext "c")
    set(std_prop "C_STANDARD 11")
endif()

if(is_msvc_driver)
    set(warn_flag "/we4996")
else()
    set(warn_flag "-Werror=deprecated-declarations")
endif()

if(NOT BUILD_CONFIG)
    set(BUILD_CONFIG "Release")
endif()

file(REMOVE_RECURSE "${WORK_DIR}")
file(MAKE_DIRECTORY "${WORK_DIR}/src")
set(src_file "${WORK_DIR}/src/probe_${LANG}.${ext}")
configure_file("${PROBE_SRC}" "${src_file}" COPYONLY)

file(TO_CMAKE_PATH "${HEADER_DIR}" header_dir_cmake)
file(WRITE "${WORK_DIR}/src/CMakeLists.txt" "
cmake_minimum_required(VERSION 3.20)
project(pauli_probe LANGUAGES ${LANG})
foreach(variant canonical legacy_circuit legacy_qis)
    add_library(\${variant} OBJECT \"${src_file}\")
    set_target_properties(\${variant} PROPERTIES ${std_prop}
        ${LANG}_STANDARD_REQUIRED YES ${LANG}_EXTENSIONS OFF)
    target_include_directories(\${variant} PRIVATE \"${header_dir_cmake}\")
    target_compile_options(\${variant} PRIVATE ${warn_flag})
endforeach()
target_compile_definitions(legacy_circuit PRIVATE PROBE_USE_LEGACY_CIRCUIT)
target_compile_definitions(legacy_qis PRIVATE PROBE_USE_LEGACY_QIS)
")

set(configure_args -S "${WORK_DIR}/src" -B "${WORK_DIR}/build")
if(GENERATOR)
    list(APPEND configure_args -G "${GENERATOR}")
endif()
if(GENERATOR_PLATFORM)
    list(APPEND configure_args -A "${GENERATOR_PLATFORM}")
endif()
if(GENERATOR_TOOLSET)
    list(APPEND configure_args -T "${GENERATOR_TOOLSET}")
endif()
if(NOT GENERATOR MATCHES "^Visual Studio")
    list(APPEND configure_args "-DCMAKE_${LANG}_COMPILER=${COMPILER}")
    list(APPEND configure_args "-DCMAKE_BUILD_TYPE=${BUILD_CONFIG}")
endif()
if(MAKE_PROGRAM)
    list(APPEND configure_args "-DCMAKE_MAKE_PROGRAM=${MAKE_PROGRAM}")
endif()
if(OSX_SYSROOT)
    list(APPEND configure_args "-DCMAKE_OSX_SYSROOT=${OSX_SYSROOT}")
endif()
if(OSX_ARCHITECTURES)
    list(APPEND configure_args "-DCMAKE_OSX_ARCHITECTURES=${OSX_ARCHITECTURES}")
endif()

execute_process(
    COMMAND "${CMAKE_COMMAND}" ${configure_args}
    RESULT_VARIABLE cfg_rc
    OUTPUT_VARIABLE cfg_out
    ERROR_VARIABLE cfg_err
)
if(NOT cfg_rc EQUAL 0)
    message(FATAL_ERROR "Configuring ${LANG} probe project failed:\n${cfg_out}\n${cfg_err}")
endif()

function(build_probe target out_rc out_diag)
    execute_process(
        COMMAND "${CMAKE_COMMAND}" --build "${WORK_DIR}/build"
            --config "${BUILD_CONFIG}" --target ${target}
        RESULT_VARIABLE rc
        OUTPUT_VARIABLE out
        ERROR_VARIABLE err
    )
    set(${out_rc} "${rc}" PARENT_SCOPE)
    set(${out_diag} "${out}\n${err}" PARENT_SCOPE)
endfunction()

build_probe(canonical canonical_rc canonical_diag)
if(NOT canonical_rc EQUAL 0)
    message(FATAL_ERROR "Canonical ${LANG} probe failed:\n${canonical_diag}")
endif()

if(COMPILER_ID MATCHES "^(GNU|Clang|AppleClang|MSVC)$")
    build_probe(legacy_circuit legacy_circuit_rc circuit_diag)
    if(legacy_circuit_rc EQUAL 0)
        message(FATAL_ERROR "Legacy circuit ${LANG} probe unexpectedly compiled without deprecation error")
    endif()
    if(NOT circuit_diag MATCHES "circuit_pauli_rxx")
        message(FATAL_ERROR "Legacy circuit ${LANG} probe diagnostic missing replacement hint:\n${circuit_diag}")
    endif()

    build_probe(legacy_qis legacy_qis_rc qis_diag)
    if(legacy_qis_rc EQUAL 0)
        message(FATAL_ERROR "Legacy QIS ${LANG} probe unexpectedly compiled without deprecation error")
    endif()
    if(NOT qis_diag MATCHES "statevector_apply_pauli_rzz")
        message(FATAL_ERROR "Legacy QIS ${LANG} probe diagnostic missing replacement hint:\n${qis_diag}")
    endif()
endif()
