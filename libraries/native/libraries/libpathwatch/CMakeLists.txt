cmake_minimum_required(VERSION 3.21)
project(pathwatch VERSION 0.1.0 LANGUAGES C)

# Linux (inotify) and Windows backends are not written yet.
if(NOT APPLE)
    message(FATAL_ERROR "libpathwatch currently builds on macOS only")
endif()

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)

add_library(pathwatch src/pathwatch_kqueue.c)
add_library(pathwatch::pathwatch ALIAS pathwatch)
set_target_properties(pathwatch PROPERTIES
    C_STANDARD 17
    C_STANDARD_REQUIRED YES
    C_EXTENSIONS NO
    VERSION ${PROJECT_VERSION}
    SOVERSION ${PROJECT_VERSION_MAJOR})
target_include_directories(pathwatch PUBLIC
    "$<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>"
    "$<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>")

set(pathwatch_package_dir "${CMAKE_INSTALL_LIBDIR}/cmake/pathwatch")
configure_package_config_file(cmake/pathwatchConfig.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/pathwatchConfig.cmake"
    INSTALL_DESTINATION "${pathwatch_package_dir}")
write_basic_package_version_file("${CMAKE_CURRENT_BINARY_DIR}/pathwatchConfigVersion.cmake"
    COMPATIBILITY SameMinorVersion)
install(TARGETS pathwatch EXPORT pathwatchTargets)
install(FILES include/pathwatch/pathwatch.h DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}/pathwatch")
install(EXPORT pathwatchTargets NAMESPACE pathwatch:: DESTINATION "${pathwatch_package_dir}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/pathwatchConfig.cmake"
    "${CMAKE_CURRENT_BINARY_DIR}/pathwatchConfigVersion.cmake"
    DESTINATION "${pathwatch_package_dir}")

option(PATHWATCH_BUILD_TESTS "Build the tests" ${PROJECT_IS_TOP_LEVEL})
if(PATHWATCH_BUILD_TESTS)
    include(CTest)
    if(BUILD_TESTING)
        add_executable(pathwatch_test tests/pathwatch_test.c)
        set_target_properties(pathwatch_test PROPERTIES C_STANDARD 17 C_STANDARD_REQUIRED YES)
        target_link_libraries(pathwatch_test PRIVATE pathwatch::pathwatch)
        add_test(NAME pathwatch COMMAND pathwatch_test)
        set_tests_properties(pathwatch PROPERTIES TIMEOUT 30)
    endif()
endif()
