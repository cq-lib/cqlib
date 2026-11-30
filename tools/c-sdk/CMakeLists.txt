cmake_minimum_required(VERSION 3.20)
project(cqlib_c_tests LANGUAGES C)
enable_testing()

# Test the staged SDK, never an implicit -l lookup in the Cargo build tree.
if(NOT CQLIB_SDK_ROOT)
    message(FATAL_ERROR "Set CQLIB_SDK_ROOT to an unpacked/staged C SDK")
endif()
file(TO_CMAKE_PATH "${CQLIB_SDK_ROOT}" CQLIB_SDK_ROOT)

find_package(cqlib CONFIG REQUIRED PATHS "${CQLIB_SDK_ROOT}" NO_DEFAULT_PATH)

if(WIN32)
    if(CMAKE_CONFIGURATION_TYPES)
        set(_cqlib_dll_dir "${CMAKE_CURRENT_BINARY_DIR}/$<CONFIG>")
    else()
        set(_cqlib_dll_dir "${CMAKE_CURRENT_BINARY_DIR}")
    endif()
    add_custom_target(cqlib_copy_shared_dll
        COMMAND ${CMAKE_COMMAND} -E make_directory "${_cqlib_dll_dir}"
        COMMAND ${CMAKE_COMMAND} -E copy_if_different
            "$<TARGET_FILE:cqlib::shared>" "${_cqlib_dll_dir}"
    )
endif()

function(cqlib_configure_test_target target_name cqlib_target is_cpp)
    if(is_cpp)
        set_target_properties(${target_name} PROPERTIES
            CXX_STANDARD 17
            CXX_STANDARD_REQUIRED YES
            CXX_EXTENSIONS OFF
        )
    else()
        set_target_properties(${target_name} PROPERTIES
            C_STANDARD 11
            C_STANDARD_REQUIRED YES
            C_EXTENSIONS OFF
        )
    endif()

    target_link_libraries(${target_name} PRIVATE ${cqlib_target})

    # The C/C++ tests call libm functions directly (fabs, sqrt, pow, etc.).
    if(UNIX AND NOT APPLE)
        target_link_libraries(${target_name} PRIVATE m)
    endif()

    # The C tests put API calls inside assert(); retain them even in Release.
    # Also force UTF-8 source/execution charset on MSVC for Unicode literals (e.g. π).
    if(MSVC)
        target_compile_options(${target_name} PRIVATE /UNDEBUG /utf-8)
    else()
        target_compile_options(${target_name} PRIVATE -UNDEBUG)
    endif()

    set_target_properties(${target_name} PROPERTIES
        BUILD_RPATH "${CQLIB_SDK_ROOT}/lib"
    )

    set(work_dir "${CMAKE_CURRENT_BINARY_DIR}/work/${target_name}")
    file(MAKE_DIRECTORY "${work_dir}")
    add_test(NAME ${target_name} COMMAND ${target_name} WORKING_DIRECTORY "${work_dir}")

    if(WIN32 AND cqlib_target STREQUAL "cqlib::shared")
        add_dependencies(${target_name} cqlib_copy_shared_dll)
    endif()
endfunction()

if(CQLIB_FULL_TESTS_DIR)
    # Full development C/C++ suite linked against the staged shared library.
    file(TO_CMAKE_PATH "${CQLIB_FULL_TESTS_DIR}" CQLIB_FULL_TESTS_DIR)
    enable_language(CXX)
    file(GLOB_RECURSE full_test_sources CONFIGURE_DEPENDS
        "${CQLIB_FULL_TESTS_DIR}/*.c"
        "${CQLIB_FULL_TESTS_DIR}/*.cpp"
    )
    list(SORT full_test_sources)
    if(NOT full_test_sources)
        message(FATAL_ERROR "No C/C++ test sources found in ${CQLIB_FULL_TESTS_DIR}")
    endif()

    foreach(src IN LISTS full_test_sources)
        file(RELATIVE_PATH rel_path "${CQLIB_FULL_TESTS_DIR}" "${src}")
        string(REGEX REPLACE "\\.(c|cpp)$" "" stem "${rel_path}")
        string(REPLACE "/" "_" target_id "${stem}")
        string(REPLACE "\\" "_" target_id "${target_id}")
        get_filename_component(ext "${src}" EXT)
        if(ext STREQUAL ".cpp")
            set(is_cpp TRUE)
        else()
            set(is_cpp FALSE)
        endif()
        set(test_target "full_${target_id}")
        add_executable(${test_target} "${src}")
        cqlib_configure_test_target(${test_target} cqlib::shared ${is_cpp})
    endforeach()
else()
    # Staged SDK consumer smoke suite: static + shared linking.
    foreach(kind static shared)
        foreach(suite circuit qis_algebra density_matrix_targets error_version)
            set(test_target c_${suite}_${kind})
            add_executable(${test_target} test_${suite}.c)
            cqlib_configure_test_target(${test_target} cqlib::${kind} FALSE)
        endforeach()
    endforeach()
endif()
