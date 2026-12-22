# Collects what reml-ide.exe needs into one folder:
#   cmake --install <build> --prefix <folder> --component ide
install(TARGETS reml-ide RUNTIME DESTINATION . COMPONENT ide)
install(FILES "${RESKIA_BUILD_DIR}/libreskia.dll" DESTINATION . COMPONENT ide)

# The C and C++ runtime that libreskia.dll needs. Debug runtimes may not be
# redistributed, so only a release build is complete.
set(CMAKE_INSTALL_SYSTEM_RUNTIME_LIBS_SKIP TRUE)
include(InstallRequiredSystemLibraries)
install(PROGRAMS ${CMAKE_INSTALL_SYSTEM_RUNTIME_LIBS} DESTINATION . COMPONENT ide)

get_filename_component(ide_repository "${CMAKE_CURRENT_SOURCE_DIR}/../../.." ABSOLUTE)
get_filename_component(ide_reskia "${RESKIA_SOURCE_DIR}/.." ABSOLUTE)
function(ide_license name)
    foreach(file IN LISTS ARGN)
        if(EXISTS "${file}")
            get_filename_component(base "${file}" NAME)
            install(FILES "${file}" DESTINATION licenses RENAME "${name}-${base}" COMPONENT ide)
        else()
            message(WARNING "License file of ${name} not found: ${file}")
        endif()
    endforeach()
endfunction()
ide_license(reml "${ide_repository}/LICENSE" "${ide_repository}/LICENSE-MIT" "${ide_repository}/LICENSE-APACHE")
ide_license(yyjson "${CMAKE_CURRENT_SOURCE_DIR}/third_party/yyjson/LICENSE")
ide_license(reskia "${ide_reskia}/LICENSE")
ide_license(skia "${RESKIA_SOURCE_DIR}/LICENSE")
# The libraries built into libreskia.dll.
ide_license(zlib "${ide_reskia}/third_party/src/zlib/LICENSE")
ide_license(libpng "${ide_reskia}/third_party/src/libpng/LICENSE.md")
ide_license(libjpeg-turbo "${ide_reskia}/third_party/src/libjpeg-turbo/LICENSE.md")
ide_license(expat "${ide_reskia}/third_party/src/expat/COPYING")
ide_license(libwebp "${ide_reskia}/third_party/src/libwebp/COPYING")
if(IDE_ACCESSIBILITY)
    install(FILES "$<TARGET_FILE:reml_accesskit>" DESTINATION . COMPONENT ide)
    ide_license(accesskit "${accesskit_DIR}/LICENSE-APACHE" "${accesskit_DIR}/LICENSE-MIT"
        "${accesskit_DIR}/LICENSE.chromium")
endif()
