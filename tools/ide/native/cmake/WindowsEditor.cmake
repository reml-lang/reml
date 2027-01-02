# Windows: the editor and the parts that draw. Not yet the processes, the file
# watcher, the sessions or the settings, which still use macOS services.

set(RESKIA_SOURCE_DIR "" CACHE PATH "Reskia source directory")
set(REML_NATIVE "${CMAKE_CURRENT_SOURCE_DIR}/../../../libraries/native")
set(REML_WINDOWS_ARCHIVES_ONLY OFF)
# UI Automation needs AccessKit C; on where its folder is given.
if(accesskit_DIR)
    set(ide_accessibility_default ON)
else()
    set(ide_accessibility_default OFF)
endif()
option(IDE_ACCESSIBILITY "Expose the list, the tabs and the search bar to UI Automation" ${ide_accessibility_default})
if(IDE_ACCESSIBILITY)
    find_package(accesskit CONFIG REQUIRED)
    set(REML_GUI_AX ON)
endif()
block()
    set(BUILD_TESTING OFF)
    add_subdirectory("${REML_NATIVE}" deps/native EXCLUDE_FROM_ALL)
endblock()

add_library(yyjson STATIC third_party/yyjson/yyjson.c)
target_include_directories(yyjson PUBLIC third_party/yyjson)

add_subdirectory(lib/processbridge)
block()
    set(BUILD_TESTING OFF)
    add_subdirectory("${REML_NATIVE}/libraries/libpathwatch" deps/pathwatch EXCLUDE_FROM_ALL)
endblock()

add_library(ide_editor STATIC app/editor.c app/document.c app/highlight.c app/output.c
    app/complete.c app/lsp_position.c app/explorer.c app/problems.c app/rows.c app/disk.c app/theme.c
    app/scrollbar.c app/search.c app/settings.c app/tabs.c app/finder.c app/session.c app/task.c app/lsp.c)
target_include_directories(ide_editor PUBLIC app)

# Colouring uses the compiler's lexer through a Rust static library, built from
# the working tree's compiler (the pinned-commit copy is for macOS releases).
find_program(IDE_CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin")
option(IDE_REML_HIGHLIGHT "Colour Reml source (needs cargo)" OFF)
if(IDE_REML_HIGHLIGHT)
    if(NOT IDE_CARGO)
        message(FATAL_ERROR "IDE_REML_HIGHLIGHT needs cargo")
    endif()
    set(ide_shim_dir "${CMAKE_CURRENT_BINARY_DIR}/shim-target")
    set(ide_shim_library "${ide_shim_dir}/release/reml_ide_shim.lib")
    add_custom_target(reml_shim_build
        COMMAND "${IDE_CARGO}" build --release --locked
            --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/shim/Cargo.toml" --target-dir "${ide_shim_dir}"
        BYPRODUCTS "${ide_shim_library}"
        COMMENT "Building the Reml lexer library"
        USES_TERMINAL VERBATIM)
    add_dependencies(ide_editor reml_shim_build)
    target_compile_definitions(ide_editor PRIVATE IDE_REML_HIGHLIGHT)
    target_include_directories(ide_editor PRIVATE shim/include)
    # What the Rust standard library needs from the system.
    target_link_libraries(ide_editor PUBLIC "${ide_shim_library}" ws2_32 userenv ntdll bcrypt advapi32)
endif()
target_link_libraries(ide_editor PUBLIC ide_core yyjson processbridge textbuffer textlayout draw uisurface::uisurface
    imebridge::imebridge windowhost::input uicomponents::tree)

if(BUILD_TESTING)
    foreach(name editor tabs views session task lsp)
        add_executable(ide_${name}_test tests/${name}_test.c)
        target_link_libraries(ide_${name}_test PRIVATE ide_editor)
        if(name STREQUAL "lsp")
            # Talks to a real language server; skipped unless IDE_REML_LSP names one.
            set(IDE_REML_LSP "" CACHE FILEPATH "The Reml language server (reml_frontend.exe) for ide_lsp")
            add_test(NAME ide_lsp COMMAND ide_lsp_test "${IDE_REML_LSP}")
            set_tests_properties(ide_lsp PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 120)
        else()
            add_test(NAME ide_${name} COMMAND ide_${name}_test)
        endif()
        # The test finds libreskia.dll next to itself.
        add_custom_command(TARGET ide_${name}_test POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy_if_different
            "${RESKIA_BUILD_DIR}/libreskia.dll" "$<TARGET_FILE_DIR:ide_${name}_test>")
    endforeach()
    if(FALSE) # Not ported yet.
    add_executable(ide_finder_test tests/finder_test.c)
    target_link_libraries(ide_finder_test PRIVATE ide_editor)
    add_test(NAME ide_finder COMMAND ide_finder_test)
    endif()
endif()

block()
    set(BUILD_TESTING OFF)
    set(FILEDIALOGBRIDGE_BUILD_EXAMPLE OFF)
    add_subdirectory("${REML_NATIVE}/libraries/libfiledialogbridge" deps/libfiledialogbridge EXCLUDE_FROM_ALL)
endblock()

add_executable(reml-ide app/win32/main.c app/win32/tree.c app/win32/box.c app/win32/findbar.c app/win32/commands.c app/win32/keys.c
    app/win32/settings_ui.c app/win32/dark.c app/watcher.c app/vim.c app/emacs.c)
target_link_libraries(reml-ide PRIVATE ide_editor pathwatch::pathwatch windowhost::windowhost windowhost::input filedialogbridge::filedialogbridge comctl32 shell32 ole32 dwmapi uxtheme)
# A window program: no console opens with it. The entry point stays main().
set_target_properties(reml-ide PROPERTIES WIN32_EXECUTABLE TRUE)
target_link_options(reml-ide PRIVATE /ENTRY:mainCRTStartup)
if(IDE_ACCESSIBILITY)
    # The shared library, as the Rust lexer already brings a Rust runtime.
    include("${REML_NATIVE}/../vendor/accesskit/windows.cmake")
    reml_windows_accesskit("${accesskit_DIR}")
    target_sources(reml-ide PRIVATE app/win32/accessibility.c)
    target_compile_definitions(reml-ide PRIVATE IDE_ACCESSIBILITY)
    add_dependencies(reml-ide accessibilitybridge_win32)
    target_link_libraries(reml-ide PRIVATE "$<TARGET_FILE:accessibilitybridge_win32>" accessibilitybridge reml_accesskit)
    add_custom_command(TARGET reml-ide POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy_if_different
        "$<TARGET_FILE:reml_accesskit>" "$<TARGET_FILE_DIR:reml-ide>")
endif()
add_custom_command(TARGET reml-ide POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy_if_different
    "${RESKIA_BUILD_DIR}/libreskia.dll" "$<TARGET_FILE_DIR:reml-ide>")

include(cmake/WindowsPackage.cmake)
