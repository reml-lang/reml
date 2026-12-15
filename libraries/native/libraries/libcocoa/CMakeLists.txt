cmake_minimum_required(VERSION 3.16)
project(libcocoa
    VERSION 1.0.0
    DESCRIPTION "C wrapper library for macOS Cocoa frameworks"
    LANGUAGES C
)

set(CMAKE_C_STANDARD 99)
set(CMAKE_C_STANDARD_REQUIRED ON)

if(NOT APPLE)
    message(FATAL_ERROR "libcocoa requires macOS")
endif()

enable_language(OBJC)
include(GNUInstallDirs)

add_subdirectory(src)

set(libcocoa_example_default OFF)
if(CMAKE_CURRENT_SOURCE_DIR STREQUAL CMAKE_SOURCE_DIR)
    set(libcocoa_example_default ON)
    if(DEFINED BUILD_EXAMPLES)
        set(libcocoa_example_default "${BUILD_EXAMPLES}")
    endif()
    if(DEFINED BUILD_TESTS)
        set(libcocoa_test_default "${BUILD_TESTS}")
    endif()
endif()
option(LIBCOCOA_BUILD_EXAMPLES "Build libcocoa example programs" "${libcocoa_example_default}")
option(LIBCOCOA_BUILD_TESTS "Build libcocoa test programs" "${libcocoa_test_default}")
if(LIBCOCOA_BUILD_EXAMPLES)
    add_subdirectory(examples)
endif()

if(LIBCOCOA_BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()

install(TARGETS libcocoa darwin_files
    EXPORT libcocoaTargets
    ARCHIVE DESTINATION ${CMAKE_INSTALL_LIBDIR}
)

install(DIRECTORY include/libcocoa
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}
    FILES_MATCHING PATTERN "*.h"
)

install(EXPORT libcocoaTargets
    FILE libcocoaConfig.cmake
    NAMESPACE libcocoa::
    DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/libcocoa
)

if(CMAKE_CURRENT_SOURCE_DIR STREQUAL CMAKE_SOURCE_DIR)
    set(CPACK_PROJECT_NAME ${PROJECT_NAME})
    set(CPACK_PROJECT_VERSION ${PROJECT_VERSION})
    include(CPack)
endif()
