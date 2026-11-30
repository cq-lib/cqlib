# Relocatable CMake package configuration for the CQLib C SDK.
#
# Exports:
#   - cqlib::static  (static library + headers + platform system libraries)
#   - cqlib::shared  (shared library + headers; Windows import lib included)

if(TARGET cqlib::static AND TARGET cqlib::shared)
    return()
endif()

get_filename_component(_cqlib_prefix "${CMAKE_CURRENT_LIST_DIR}/../../.." ABSOLUTE)
set(_cqlib_include_dir "${_cqlib_prefix}/include")

if(NOT EXISTS "${_cqlib_include_dir}/cqlib_c.h")
    set(cqlib_FOUND FALSE)
    set(cqlib_NOT_FOUND_MESSAGE "cqlib_c.h not found under ${_cqlib_include_dir}")
    return()
endif()

if(WIN32)
    set(_cqlib_static_lib "${_cqlib_prefix}/lib/binding_c.lib")
    set(_cqlib_shared_lib "${_cqlib_prefix}/bin/binding_c.dll")
    set(_cqlib_shared_implib "${_cqlib_prefix}/lib/binding_c.dll.lib")
elseif(APPLE)
    set(_cqlib_static_lib "${_cqlib_prefix}/lib/libbinding_c.a")
    set(_cqlib_shared_lib "${_cqlib_prefix}/lib/libbinding_c.dylib")
else()
    set(_cqlib_static_lib "${_cqlib_prefix}/lib/libbinding_c.a")
    set(_cqlib_shared_lib "${_cqlib_prefix}/lib/libbinding_c.so")
endif()

if(NOT EXISTS "${_cqlib_static_lib}" OR NOT EXISTS "${_cqlib_shared_lib}")
    set(cqlib_FOUND FALSE)
    set(cqlib_NOT_FOUND_MESSAGE
        "Expected CQLib libraries not found under ${_cqlib_prefix}")
    return()
endif()

if(WIN32 AND NOT EXISTS "${_cqlib_shared_implib}")
    set(cqlib_FOUND FALSE)
    set(cqlib_NOT_FOUND_MESSAGE
        "Expected CQLib import library not found: ${_cqlib_shared_implib}")
    return()
endif()

if(NOT TARGET cqlib::static)
    add_library(cqlib::static STATIC IMPORTED)
    set_target_properties(cqlib::static PROPERTIES
        IMPORTED_LOCATION "${_cqlib_static_lib}"
        INTERFACE_INCLUDE_DIRECTORIES "${_cqlib_include_dir}"
    )
    if(WIN32)
        set_target_properties(cqlib::static PROPERTIES
            INTERFACE_LINK_LIBRARIES "ntdll;ws2_32;bcrypt;userenv;advapi32"
        )
    elseif(APPLE)
        set_target_properties(cqlib::static PROPERTIES
            INTERFACE_LINK_LIBRARIES "c++;-framework CoreFoundation"
        )
    else()
        include(CMakeFindDependencyMacro)
        find_dependency(Threads)
        set_target_properties(cqlib::static PROPERTIES
            INTERFACE_LINK_LIBRARIES "Threads::Threads;${CMAKE_DL_LIBS};m"
        )
    endif()
endif()

if(NOT TARGET cqlib::shared)
    add_library(cqlib::shared SHARED IMPORTED)
    set_target_properties(cqlib::shared PROPERTIES
        IMPORTED_LOCATION "${_cqlib_shared_lib}"
        INTERFACE_INCLUDE_DIRECTORIES "${_cqlib_include_dir}"
    )
    if(WIN32)
        set_target_properties(cqlib::shared PROPERTIES
            IMPORTED_IMPLIB "${_cqlib_shared_implib}"
        )
    elseif(UNIX AND NOT APPLE)
        set_target_properties(cqlib::shared PROPERTIES
            IMPORTED_NO_SONAME TRUE
        )
    endif()
endif()

unset(_cqlib_prefix)
unset(_cqlib_include_dir)
unset(_cqlib_static_lib)
unset(_cqlib_shared_lib)
unset(_cqlib_shared_implib)
