cmake_minimum_required(VERSION 3.24)
project(windowhost VERSION 0.1.0 LANGUAGES C)

include(CTest)
set(CMAKE_C_STANDARD 17)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

if(BUILD_TESTING)
    add_executable(window_host_tests src/window_host.c tests/lifecycle.c)
    target_include_directories(window_host_tests PRIVATE include src)
    add_test(NAME window_host_lifecycle COMMAND window_host_tests)
endif()

option(WINDOWHOST_WAYLAND "Linux の Wayland と xdg-shell を有効にする" OFF)
if(WINDOWHOST_WAYLAND AND NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
    message(FATAL_ERROR "Wayland 実装には Linux が必要です")
endif()
if(NOT APPLE AND NOT WIN32 AND NOT WINDOWHOST_WAYLAND)
    if(NOT BUILD_TESTING)
        message(FATAL_ERROR "Linux では WINDOWHOST_WAYLAND を有効にしてください。")
    endif()
    message(STATUS "Only the portable lifecycle test is available on this platform.")
    return()
endif()

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)

add_library(windowhost STATIC src/window_host.c)
add_library(windowhost::windowhost ALIAS windowhost)
target_include_directories(windowhost
    PUBLIC
        "$<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>"
        "$<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>"
    PRIVATE src)
if(WINDOWHOST_WAYLAND)
    find_package(PkgConfig REQUIRED)
    find_package(Threads REQUIRED)
    pkg_check_modules(WH_WAYLAND REQUIRED IMPORTED_TARGET wayland-client>=1.18)
    pkg_get_variable(protocols wayland-protocols pkgdatadir)
    find_program(scanner wayland-scanner REQUIRED)
    set(xml "${protocols}/stable/xdg-shell/xdg-shell.xml")
    set(protocol "${CMAKE_CURRENT_BINARY_DIR}/xdg-shell")
    add_custom_command(OUTPUT "${protocol}.h" "${protocol}.c"
        COMMAND "${scanner}" client-header "${xml}" "${protocol}.h"
        COMMAND "${scanner}" private-code "${xml}" "${protocol}.c"
        DEPENDS "${xml}" VERBATIM)
    target_sources(windowhost PRIVATE src/wayland/window.c "${protocol}.c" "${protocol}.h")
    target_include_directories(windowhost PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
    target_link_libraries(windowhost PRIVATE PkgConfig::WH_WAYLAND Threads::Threads m)
    set(windowhost_native_header include/windowhost/wayland.h)
    pkg_check_modules(WH_XKB REQUIRED IMPORTED_TARGET xkbcommon)
    add_library(windowhost_input STATIC src/wayland/input.c)
    target_include_directories(windowhost_input PRIVATE src)
    target_link_libraries(windowhost_input PUBLIC windowhost PRIVATE PkgConfig::WH_WAYLAND PkgConfig::WH_XKB)
    if(BUILD_TESTING)
        add_executable(window_host_wayland_input tests/wayland_input.c)
        target_include_directories(window_host_wayland_input PRIVATE src)
        target_link_libraries(window_host_wayland_input PRIVATE windowhost PkgConfig::WH_WAYLAND PkgConfig::WH_XKB)
        add_test(NAME window_host_wayland_input COMMAND window_host_wayland_input)
    endif()
elseif(WIN32)
    target_sources(windowhost PRIVATE src/win32/window.c)
    set(windowhost_native_header include/windowhost/win32.h)
    target_compile_definitions(windowhost PRIVATE _WIN32_WINNT=0x0A00)
    target_link_libraries(windowhost PRIVATE user32)
    add_library(windowhost_input STATIC src/win32/input.c)
    target_compile_definitions(windowhost_input PRIVATE _WIN32_WINNT=0x0A00)
    target_link_libraries(windowhost_input PUBLIC windowhost PRIVATE comctl32 user32)
else()
    if(NOT TARGET libcocoa::libcocoa)
        find_package(libcocoa CONFIG REQUIRED)
    endif()
    set(windowhost_native_header include/windowhost/macos.h)
    target_sources(windowhost PRIVATE src/macos/macos.c)
    target_link_libraries(windowhost PRIVATE libcocoa::libcocoa)

    add_library(windowhost_input STATIC src/macos/input.c)
    target_link_libraries(windowhost_input PUBLIC windowhost PRIVATE libcocoa::libcocoa)

    add_executable(window_host_demo MACOSX_BUNDLE examples/two-windows/main.c)
    target_link_libraries(window_host_demo PRIVATE windowhost::windowhost libcocoa::libcocoa)
    set_target_properties(window_host_demo PROPERTIES
        OUTPUT_NAME "Window Host Demo"
        MACOSX_BUNDLE_GUI_IDENTIFIER "org.libwindowhost.demo")
endif()

if(TARGET windowhost_input)
    add_library(windowhost::input ALIAS windowhost_input)
    set_target_properties(windowhost_input PROPERTIES EXPORT_NAME input)
endif()

set(windowhost_package_dir "${CMAKE_INSTALL_LIBDIR}/cmake/windowhost")
configure_package_config_file(cmake/windowhostConfig.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/windowhostConfig.cmake"
    INSTALL_DESTINATION "${windowhost_package_dir}")
write_basic_package_version_file("${CMAKE_CURRENT_BINARY_DIR}/windowhostConfigVersion.cmake"
    COMPATIBILITY SameMinorVersion)
install(TARGETS windowhost EXPORT windowhostTargets
    ARCHIVE DESTINATION "${CMAKE_INSTALL_LIBDIR}")
install(FILES include/windowhost/windowhost.h "${windowhost_native_header}"
    DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}/windowhost")
if(TARGET windowhost_input)
    install(TARGETS windowhost_input EXPORT windowhostTargets
        ARCHIVE DESTINATION "${CMAKE_INSTALL_LIBDIR}")
    install(FILES include/windowhost/input.h DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}/windowhost")
    if(APPLE)
        install(FILES include/windowhost/macos_input.h DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}/windowhost")
    endif()
endif()
install(EXPORT windowhostTargets NAMESPACE windowhost::
    DESTINATION "${windowhost_package_dir}")
install(FILES
    "${CMAKE_CURRENT_BINARY_DIR}/windowhostConfig.cmake"
    "${CMAKE_CURRENT_BINARY_DIR}/windowhostConfigVersion.cmake"
    DESTINATION "${windowhost_package_dir}")

if(BUILD_TESTING AND WIN32)
    add_executable(window_host_win32_input tests/win32_input.c)
    target_compile_definitions(window_host_win32_input PRIVATE _WIN32_WINNT=0x0A00)
    target_link_libraries(window_host_win32_input PRIVATE windowhost::input)
    add_test(NAME window_host_win32_input COMMAND window_host_win32_input)
    add_executable(window_host_win32_smoke tests/win32_smoke.c)
    target_compile_definitions(window_host_win32_smoke PRIVATE _WIN32_WINNT=0x0A00)
    target_link_libraries(window_host_win32_smoke PRIVATE windowhost::windowhost)
    add_test(NAME window_host_win32_smoke COMMAND window_host_win32_smoke)
elseif(BUILD_TESTING AND APPLE)
    add_executable(window_host_macos_smoke tests/macos_smoke.c)
    target_link_libraries(window_host_macos_smoke PRIVATE windowhost::windowhost libcocoa::libcocoa)
    add_test(NAME window_host_macos_smoke COMMAND window_host_macos_smoke)

    add_executable(window_host_macos_input tests/macos_input.c)
    target_link_libraries(window_host_macos_input PRIVATE windowhost::input libcocoa::libcocoa)
    add_test(NAME window_host_macos_input COMMAND window_host_macos_input)

    add_test(NAME window_host_installed_package
        COMMAND "${CMAKE_COMMAND}"
            "-Dbuild_dir=${CMAKE_CURRENT_BINARY_DIR}"
            "-Dtest_dir=${CMAKE_CURRENT_BINARY_DIR}/Testing/windowhost-installed/$<CONFIG>"
            "-Dpackage_dir=${windowhost_package_dir}"
            "-Dlibcocoa_dir=${libcocoa_DIR}"
            "-Dconfig=$<CONFIG>"
            "-Dctest_command=${CMAKE_CTEST_COMMAND}"
            "-DCMAKE_OSX_ARCHITECTURES=${CMAKE_OSX_ARCHITECTURES}"
            "-DCMAKE_OSX_DEPLOYMENT_TARGET=${CMAKE_OSX_DEPLOYMENT_TARGET}"
            "-DCMAKE_OSX_SYSROOT=${CMAKE_OSX_SYSROOT}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/installed-package.cmake")
endif()
