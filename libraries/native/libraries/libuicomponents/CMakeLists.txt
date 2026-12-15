cmake_minimum_required(VERSION 3.21)
project(uicomponents VERSION 0.1.0 LANGUAGES C)

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)
include(CTest)

add_library(uicomponents_core STATIC src/core.c src/layout.c)
add_library(uicomponents::core ALIAS uicomponents_core)
add_library(uicomponents_tree STATIC src/tree.c)
add_library(uicomponents::tree ALIAS uicomponents_tree)
set_target_properties(uicomponents_tree PROPERTIES EXPORT_NAME tree)
add_library(uicomponents_widgets STATIC src/widgets.c src/paint.c)
add_library(uicomponents::widgets ALIAS uicomponents_widgets)
target_link_libraries(uicomponents_widgets PUBLIC uicomponents::core)
add_library(uicomponents_classic STATIC src/classic.c)
add_library(uicomponents::classic ALIAS uicomponents_classic)
target_link_libraries(uicomponents_classic PUBLIC uicomponents::widgets)
if(UNIX AND NOT APPLE)
    target_link_libraries(uicomponents_classic PRIVATE m)
endif()

set_target_properties(uicomponents_core PROPERTIES EXPORT_NAME core)
set_target_properties(uicomponents_widgets PROPERTIES EXPORT_NAME widgets)
set_target_properties(uicomponents_classic PROPERTIES EXPORT_NAME classic)
foreach(target IN ITEMS uicomponents_core uicomponents_tree uicomponents_widgets uicomponents_classic)
    target_compile_features(${target} PUBLIC c_std_17)
    set_target_properties(${target} PROPERTIES C_STANDARD 17 C_STANDARD_REQUIRED YES C_EXTENSIONS NO)
    target_include_directories(${target} PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
        $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>)
endforeach()

if(BUILD_TESTING)
    add_executable(uicomponents_layout_tests tests/layout.c)
    target_link_libraries(uicomponents_layout_tests PRIVATE uicomponents::core)
    add_test(NAME uicomponents.layout COMMAND uicomponents_layout_tests)

    add_executable(uicomponents_tree_tests tests/tree.c)
    target_link_libraries(uicomponents_tree_tests PRIVATE uicomponents::tree)
    set_target_properties(uicomponents_tree_tests PROPERTIES C_EXTENSIONS NO)
    add_test(NAME uicomponents.tree COMMAND uicomponents_tree_tests)

    add_executable(uicomponents_tests tests/tests.c)
    target_link_libraries(uicomponents_tests PRIVATE uicomponents::widgets)
    set_target_properties(uicomponents_tests PROPERTIES C_EXTENSIONS NO)
    foreach(case IN ITEMS button checkbox radio cancellation lifetime paint popup)
        add_test(NAME uicomponents.${case} COMMAND uicomponents_tests ${case})
    endforeach()

    add_executable(uicomponents_classic_tests tests/classic.c)
    target_link_libraries(uicomponents_classic_tests PRIVATE uicomponents::classic)
    set_target_properties(uicomponents_classic_tests PROPERTIES C_EXTENSIONS NO)
    add_test(NAME uicomponents.classic_button COMMAND uicomponents_classic_tests)

    add_executable(uicomponents_classic_checkbox_tests tests/classic_checkbox.c)
    target_link_libraries(uicomponents_classic_checkbox_tests PRIVATE uicomponents::classic)
    set_target_properties(uicomponents_classic_checkbox_tests PROPERTIES C_EXTENSIONS NO)
    add_test(NAME uicomponents.classic_checkbox COMMAND uicomponents_classic_checkbox_tests)

    add_executable(uicomponents_classic_radio_tests tests/classic_radio.c)
    target_link_libraries(uicomponents_classic_radio_tests PRIVATE uicomponents::classic)
    set_target_properties(uicomponents_classic_radio_tests PROPERTIES C_EXTENSIONS NO)
    add_test(NAME uicomponents.classic_radio COMMAND uicomponents_classic_radio_tests)
endif()

option(UICOMPONENTS_BUILD_MACOS_DEMO "Build the AppKit form demo" OFF)
if(UICOMPONENTS_BUILD_MACOS_DEMO)
    if(NOT CMAKE_SYSTEM_NAME STREQUAL "Darwin")
        message(FATAL_ERROR "UICOMPONENTS_BUILD_MACOS_DEMO requires macOS")
    endif()
    if(NOT TARGET libcocoa::libcocoa)
        find_package(libcocoa CONFIG REQUIRED)
    endif()
    add_executable(uicomponents_demo MACOSX_BUNDLE examples/macos/main.c)
    target_link_libraries(uicomponents_demo PRIVATE
        uicomponents::widgets libcocoa::libcocoa)
    set_target_properties(uicomponents_demo PROPERTIES
        MACOSX_BUNDLE_GUI_IDENTIFIER org.libuicomponents.demo
        MACOSX_BUNDLE_BUNDLE_NAME "UI Components"
        MACOSX_BUNDLE_BUNDLE_VERSION "${PROJECT_VERSION}"
        MACOSX_BUNDLE_SHORT_VERSION_STRING "${PROJECT_VERSION}")
endif()

set(package_dir "${CMAKE_INSTALL_LIBDIR}/cmake/uicomponents")
configure_package_config_file(cmake/uicomponentsConfig.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/uicomponentsConfig.cmake"
    INSTALL_DESTINATION "${package_dir}")
write_basic_package_version_file("${CMAKE_CURRENT_BINARY_DIR}/uicomponentsConfigVersion.cmake"
    VERSION "${PROJECT_VERSION}" COMPATIBILITY SameMinorVersion)

install(TARGETS uicomponents_core uicomponents_tree uicomponents_widgets uicomponents_classic
    EXPORT uicomponentsTargets ARCHIVE DESTINATION "${CMAKE_INSTALL_LIBDIR}")
install(DIRECTORY include/uicomponents DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}")
install(EXPORT uicomponentsTargets NAMESPACE uicomponents:: DESTINATION "${package_dir}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/uicomponentsConfig.cmake"
              "${CMAKE_CURRENT_BINARY_DIR}/uicomponentsConfigVersion.cmake"
        DESTINATION "${package_dir}")
