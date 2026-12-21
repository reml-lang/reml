cmake_minimum_required(VERSION 3.20)
if(POLICY CMP0091)
    cmake_policy(SET CMP0091 NEW)
endif()
project(reml_runtime C)

if(WIN32)
    # Use the same CRT so the runtime and tests can share FILE* objects.
    set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)
endif()

option(REML_RUNTIME_ENABLE_DEBUG "Enable runtime debug instrumentation" OFF)
option(REML_RUNTIME_RUST_EMBEDDED "Link beside the Rust runtime strong exports" OFF)
set(REML_RUNTIME_RUST_TEST_ARCHIVE "" CACHE FILEPATH
    "Rust正準providerを必要とする試験へ接続する実runtime staticlib")
option(REML_RUNTIME_RUST_TEST_NUMERIC "Rust試験archiveでnumeric featureを有効にした場合に指定" OFF)

include(${CMAKE_CURRENT_LIST_DIR}/generated/v3/sources.cmake)

set(RUNTIME_SOURCES
    src/adt.c
    src/array.c
    src/boxing.c
    src/checked_arithmetic.c
    src/closure.c
    src/checked_abi_fallbacks.c
    src/std_system_audit_exports.c
    ${REML_STDLIB_V3_NATIVE_SOURCES}
    src/std_encode_schema_exports.c
    src/std_errors_adt_exports.c
    src/std_system_diagnostics_exports.c
    src/std_collections_iter_exports.c
    src/std_concurrency_atomic_exports.c
    src/std_system_runtime_exports.c
    src/std_text_exports.c
    src/std_interop_c_raw_exports.c
    src/std_text_unicode_exports.c
    src/effects/scheduler.c
    src/effects/stack.c
    src/ffi_bridge.c
    src/fixed_integer.c
    src/mem_alloc.c
    src/intrinsics.c
    src/op_level_stubs.c
    src/panic.c
    src/print_i64.c
    src/print_str.c
    src/refcount.c
    src/result.c
    src/record.c
    src/os.c
    src/string_compare.c
    src/string_concat.c
    src/string_concat_parts.c
    src/string_data.c
    src/regex_match.c
    src/set.c
    src/source_metadata.c
    src/tuple.c
    src/windows_rust_hook_fallbacks.c
)

if(NOT REML_RUNTIME_RUST_EMBEDDED)
    list(APPEND RUNTIME_SOURCES
        src/parse_stub.c
    )
endif()

add_library(reml_runtime STATIC ${RUNTIME_SOURCES})
target_include_directories(reml_runtime PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/include)

set_target_properties(reml_runtime PROPERTIES
    C_STANDARD 11
    C_STANDARD_REQUIRED ON
    # The Rust runtime also includes this archive in its cdylib.
    # Use position-independent code so ELF TLS and data relocations work in shared libraries.
    POSITION_INDEPENDENT_CODE ON
    ARCHIVE_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}
    MSVC_RUNTIME_LIBRARY MultiThreadedDLL
)

if(MSVC)
    target_compile_options(reml_runtime PRIVATE /W4 /WX- /utf-8 /permissive- /experimental:c11atomics)
    target_compile_definitions(reml_runtime PRIVATE _CRT_SECURE_NO_WARNINGS WIN32_LEAN_AND_MEAN)
else()
    target_compile_options(reml_runtime PRIVATE -Wall -Wextra -Wpedantic -O2)
endif()

if(REML_RUNTIME_ENABLE_DEBUG)
    target_compile_definitions(reml_runtime PUBLIC DEBUG)
endif()

find_path(PCRE2_INCLUDE_DIR pcre2.h)
find_library(PCRE2_LIBRARY pcre2-8)
if(NOT PCRE2_INCLUDE_DIR OR NOT PCRE2_LIBRARY)
    message(FATAL_ERROR "PCRE2 not found. Set PCRE2_INCLUDE_DIR and PCRE2_LIBRARY.")
endif()
if(REML_RUNTIME_RUST_EMBEDDED)
    target_compile_definitions(reml_runtime PRIVATE REML_RUNTIME_RUST_EMBEDDED)
endif()
message(STATUS "Reml runtime compiler: ${CMAKE_C_COMPILER_ID} ${CMAKE_C_COMPILER_VERSION}")
message(STATUS "Reml runtime architecture: ${CMAKE_SYSTEM_PROCESSOR}")
message(STATUS "Reml runtime PCRE2 include: ${PCRE2_INCLUDE_DIR}")
message(STATUS "Reml runtime PCRE2 library: ${PCRE2_LIBRARY}")
target_include_directories(reml_runtime PRIVATE ${PCRE2_INCLUDE_DIR})
target_link_libraries(reml_runtime PRIVATE ${PCRE2_LIBRARY})
if(UNIX AND NOT APPLE)
    target_link_libraries(reml_runtime PRIVATE dl m)
endif()
target_compile_definitions(reml_runtime PRIVATE REML_RUNTIME_USE_PCRE2)

function(reml_runtime_link_test_provider name)
    if((name STREQUAL "test_checked_abi_numeric" OR
        name STREQUAL "test_generator_from_fn" OR
        name STREQUAL "test_option_abi" OR
        name STREQUAL "test_std_time_contract" OR
        name STREQUAL "test_std_collections_slot_contract" OR
        name STREQUAL "test_std_collections_containers_contract") AND
       REML_RUNTIME_RUST_TEST_ARCHIVE)
        if(NOT APPLE AND NOT WIN32 AND NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
            message(FATAL_ERROR "Rust試験archive接続の対象はDarwin/Linux/Windowsです")
        endif()
        if(NOT EXISTS "${REML_RUNTIME_RUST_TEST_ARCHIVE}")
            message(FATAL_ERROR "Rust試験archiveが存在しません: ${REML_RUNTIME_RUST_TEST_ARCHIVE}")
        endif()
        # Use the provider set embedded in the Rust archive by itself.
        target_include_directories(${name} PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/include)
        target_link_libraries(${name} PRIVATE
            "${REML_RUNTIME_RUST_TEST_ARCHIVE}" ${PCRE2_LIBRARY}
        )
        if(APPLE)
            # Match the macOS frameworks the AOT linker passes for the Rust runtime
            # (backend/llvm/src/runtime_link.rs), including the GPU/GUI providers.
            target_link_libraries(${name} PRIVATE
                "-framework Security" "-framework CoreFoundation" "-framework CoreServices"
                "-framework Foundation" "-framework Metal" "-framework ImageIO"
                "-framework CoreGraphics" "-framework AppKit" "-framework UserNotifications"
                objc
            )
        elseif(WIN32)
            target_link_libraries(${name} PRIVATE
                ws2_32 bcrypt advapi32 userenv synchronization ntdll shell32 ole32
            )
        else()
            # Link the single Rust provider with the Linux Rust standard library's system dependencies.
            find_package(Threads REQUIRED)
            target_link_libraries(${name} PRIVATE Threads::Threads ${CMAKE_DL_LIBS} m rt util)
        endif()
        # Keep debug tests enabled when switching providers. They require a debug archive.
        if(REML_RUNTIME_ENABLE_DEBUG)
            target_compile_definitions(${name} PRIVATE DEBUG)
        endif()
    else()
        target_link_libraries(${name} PRIVATE reml_runtime)
    endif()
endfunction()

function(reml_runtime_add_test name)
    add_executable(${name} tests/${name}.c)
    reml_runtime_link_test_provider(${name})
    if(APPLE)
        # Allow only the weak import that Rust consumers check for null when unlinked.
        target_link_options(${name} PRIVATE
            "LINKER:-U,_reml_std_concurrency_task_scope_finish_registered"
        )
    endif()
    if(MSVC)
        target_compile_options(${name} PRIVATE /W4 /WX- /utf-8 /permissive- /experimental:c11atomics)
        target_compile_definitions(${name} PRIVATE _CRT_SECURE_NO_WARNINGS WIN32_LEAN_AND_MEAN)
    else()
        target_compile_options(${name} PRIVATE -Wall -Wextra -Wpedantic)
    endif()
    add_test(NAME ${name} COMMAND ${name} ${ARGN})
endfunction()

include(CTest)
if(BUILD_TESTING)
    add_library(reml_ffi_test_fixture SHARED tests/fixtures/ffi_test_fixture.c)
    set_target_properties(reml_ffi_test_fixture PROPERTIES
        C_STANDARD 11
        C_STANDARD_REQUIRED ON
        WINDOWS_EXPORT_ALL_SYMBOLS ON
    )
    if(WIN32)
        set_target_properties(reml_ffi_test_fixture PROPERTIES
            OUTPUT_NAME "reml_ffi_寿命"
            PREFIX ""
        )
    endif()
    reml_runtime_add_test(test_std_interop_c_dsl)
    target_compile_definitions(test_std_interop_c_dsl PRIVATE
        REML_FFI_TEST_LIBRARY="$<TARGET_FILE:reml_ffi_test_fixture>"
    )
    add_dependencies(test_std_interop_c_dsl reml_ffi_test_fixture)
    add_test(NAME test_ffi_resource_cleanup_diagnostics
        COMMAND "${CMAKE_COMMAND}"
            "-DRESOURCE_TEST=$<TARGET_FILE:test_std_interop_c_dsl>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/check_ffi_resource_cleanup.cmake")
    if(WIN32 OR APPLE OR CMAKE_SYSTEM_NAME STREQUAL "Linux")
        if(WIN32)
            reml_runtime_add_test(test_ffi_library_lifetime)
            set_tests_properties(test_ffi_library_lifetime PROPERTIES
                WORKING_DIRECTORY "$<TARGET_FILE_DIR:reml_ffi_test_fixture>")
        else()
            find_package(Threads REQUIRED)
            reml_runtime_add_test(test_ffi_library_lifetime $<TARGET_FILE:reml_ffi_test_fixture>)
            target_link_libraries(test_ffi_library_lifetime PRIVATE Threads::Threads)
        endif()
        # この試験で使うproviderのローダー解放だけを数える。
        add_library(reml_ffi_lifetime_test_provider OBJECT src/std_interop_platform_exports.c)
        if(WIN32)
            target_compile_definitions(reml_ffi_lifetime_test_provider PRIVATE
                reml_os_library_close=reml_test_library_close)
        else()
            target_compile_definitions(reml_ffi_lifetime_test_provider PRIVATE dlclose=reml_test_dlclose)
        endif()
        set_target_properties(reml_ffi_lifetime_test_provider PROPERTIES
            C_STANDARD 11
            C_STANDARD_REQUIRED ON
        )
        target_sources(test_ffi_library_lifetime PRIVATE $<TARGET_OBJECTS:reml_ffi_lifetime_test_provider>)
        add_dependencies(test_ffi_library_lifetime reml_ffi_test_fixture)
        set_tests_properties(test_ffi_library_lifetime PROPERTIES TIMEOUT 15)
    endif()
    reml_runtime_add_test(test_mem_alloc)
    reml_runtime_add_test(test_refcount)
    reml_runtime_add_test(test_string_raw_owner)
    reml_runtime_add_test(test_ffi_bridge)
    reml_runtime_add_test(test_os)
    reml_runtime_add_test(test_set)
    reml_runtime_add_test(test_parse_stub)
    reml_runtime_add_test(test_match_check)
    reml_runtime_add_test(test_option_abi)
    reml_runtime_add_test(test_checked_abi_layout)
    reml_runtime_add_test(test_checked_abi_fallbacks)
    if(NOT REML_RUNTIME_RUST_TEST_ARCHIVE)
        set(reml_checked_abi_numeric_provider c-only)
    elseif(REML_RUNTIME_RUST_TEST_NUMERIC)
        set(reml_checked_abi_numeric_provider rust-numeric)
    else()
        set(reml_checked_abi_numeric_provider rust-default)
    endif()
    reml_runtime_add_test(test_checked_abi_numeric ${reml_checked_abi_numeric_provider})
    set_tests_properties(test_checked_abi_numeric PROPERTIES TIMEOUT 15)
    reml_runtime_add_test(test_raw_layout_bundle)
    reml_runtime_add_test(test_generator)
    reml_runtime_add_test(test_generator_from_fn)
    if(REML_RUNTIME_RUST_TEST_ARCHIVE)
        target_compile_definitions(test_generator_from_fn PRIVATE REML_TEST_RUST_GENERATOR)
    endif()
    reml_runtime_add_test(test_source_metadata)
    reml_runtime_add_test(test_std_path_contract)
    # The canonical time and Set providers exist only in the Rust runtime, so these two
    # contracts link only when the Rust test archive is given.
    if(REML_RUNTIME_RUST_TEST_ARCHIVE)
        reml_runtime_add_test(test_std_time_contract)
    else()
        message(STATUS "Reml runtime: skipping Rust-provider contracts without REML_RUNTIME_RUST_TEST_ARCHIVE")
    endif()
    reml_runtime_add_test(test_std_io_contract)
    set_tests_properties(test_std_io_contract PROPERTIES WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    reml_runtime_add_test(test_std_collections_list_contract)
    if(REML_RUNTIME_RUST_TEST_ARCHIVE)
        reml_runtime_add_test(test_std_collections_slot_contract)
        reml_runtime_add_test(test_std_collections_containers_contract)
    endif()
    reml_runtime_add_test(test_std_text_contract)
    reml_runtime_add_test(test_std_system_environment_contract)
endif()
