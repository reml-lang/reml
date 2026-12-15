set(install_config)
if(NOT config STREQUAL "")
    set(install_config --config "${config}")
endif()

file(REMOVE_RECURSE "${test_dir}")
set(prefix "${test_dir}/prefix")
execute_process(COMMAND "${CMAKE_COMMAND}" --install "${build_dir}" --prefix "${prefix}" ${install_config}
    COMMAND_ERROR_IS_FATAL ANY)

set(relocated_prefix "${test_dir}/relocated prefix")
file(RENAME "${prefix}" "${relocated_prefix}")
set(package "${relocated_prefix}/${package_dir}")
if(NOT EXISTS "${package}/windowhostConfig.cmake")
    message(FATAL_ERROR "windowhostConfig.cmake was not installed to ${package}")
endif()

foreach(consumer IN ITEMS installed-consumer installed-native-consumer)
    file(COPY "${CMAKE_CURRENT_LIST_DIR}/${consumer}" DESTINATION "${test_dir}")
    set(consumer_build "${test_dir}/${consumer}-build")
    execute_process(COMMAND "${CMAKE_COMMAND}"
        -S "${test_dir}/${consumer}" -B "${consumer_build}"
        "-Dwindowhost_DIR=${package}"
        "-Dlibcocoa_DIR=${libcocoa_dir}"
        "-DCMAKE_OSX_ARCHITECTURES=${CMAKE_OSX_ARCHITECTURES}"
        "-DCMAKE_OSX_DEPLOYMENT_TARGET=${CMAKE_OSX_DEPLOYMENT_TARGET}"
        "-DCMAKE_OSX_SYSROOT=${CMAKE_OSX_SYSROOT}"
        COMMAND_ERROR_IS_FATAL ANY)
    execute_process(COMMAND "${CMAKE_COMMAND}" --build "${consumer_build}" --config Release
        COMMAND_ERROR_IS_FATAL ANY)
    execute_process(COMMAND "${ctest_command}" --test-dir "${consumer_build}" -C Release
        --output-on-failure --no-tests=error
        COMMAND_ERROR_IS_FATAL ANY)
endforeach()
