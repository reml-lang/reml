cmake_minimum_required(VERSION 3.26)
project(reml_ide LANGUAGES C CXX OBJC)

if(NOT APPLE)
    message(FATAL_ERROR "The native IDE currently builds on macOS.")
endif()

set(CMAKE_C_STANDARD 17)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)
include(CTest)
include(cmake/IdeDependencies.cmake)

add_subdirectory(lib/processbridge)
add_subdirectory(lib/textbuffer)
add_subdirectory(../../../libraries/native/libraries/libtextlayout deps/libtextlayout)
add_subdirectory(../../../libraries/native/libraries/libdraw deps/libdraw)

add_library(yyjson STATIC third_party/yyjson/yyjson.c)
target_include_directories(yyjson PUBLIC third_party/yyjson)

add_library(ide_editor STATIC app/editor.c app/document.c app/file.c app/highlight.c app/output.c app/task.c
    app/complete.c app/explorer.c app/lsp.c app/problems.c app/rows.c app/disk.c app/watcher.c
    app/settings.c app/settings_window.c app/theme.c app/scrollbar.c app/search.c
    app/findbar.c app/tabs.c app/session.c app/finder.c app/palette.c app/fileops.c app/pathset.c app/tree_model.c)
target_include_directories(ide_editor PUBLIC app)
target_link_libraries(ide_editor PUBLIC
    textbuffer textlayout draw uisurface::uisurface imebridge::imebridge windowhost::input
    processbridge libcocoa::libcocoa uicomponents::tree
    PRIVATE atomicwrite::atomicwrite pathwatch::pathwatch yyjson)

# Colouring uses the compiler's lexer through a Rust static library.
find_program(IDE_CARGO cargo HINTS "$ENV{HOME}/.cargo/bin")
if(IDE_CARGO)
    set(ide_highlight_default ON)
else()
    set(ide_highlight_default OFF)
endif()
option(IDE_REML_HIGHLIGHT "Colour Reml source (needs cargo)" ${ide_highlight_default})
if(IDE_REML_HIGHLIGHT)
    # The compiler is built from a pinned commit, so that unfinished work in the
    # repository does not break the IDE. The whole commit is extracted because
    # the compiler embeds files from docs, tests and elsewhere. The shim is
    # copied into it, keeping the relative path in its manifest valid.
    option(IDE_REML_WORKING_TREE "Build the lexer from the compiler's working tree instead" OFF)
    set(IDE_REVISION_reml 209ca5a1d5ed6e1d91cae6747d9e2b48e1cc26a8 CACHE STRING "Pinned compiler commit")
    get_filename_component(ide_reml_root "${CMAKE_CURRENT_SOURCE_DIR}/../../.." ABSOLUTE)
    if(IDE_REML_WORKING_TREE)
        set(ide_shim_source "${CMAKE_CURRENT_SOURCE_DIR}/shim")
    else()
        set(ide_pinned "${CMAKE_CURRENT_BINARY_DIR}/deps/reml/${IDE_REVISION_reml}")
        if(NOT EXISTS "${ide_pinned}/compiler/frontend/Cargo.toml")
            find_package(Git REQUIRED)
            file(MAKE_DIRECTORY "${ide_pinned}")
            execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${ide_reml_root}" archive --format=tar
                "--output=${ide_pinned}.tar" "${IDE_REVISION_reml}"
                RESULT_VARIABLE ide_result ERROR_VARIABLE ide_error)
            if(NOT ide_result STREQUAL "0")
                message(FATAL_ERROR "Cannot extract the compiler at ${IDE_REVISION_reml}: ${ide_error}")
            endif()
            file(ARCHIVE_EXTRACT INPUT "${ide_pinned}.tar" DESTINATION "${ide_pinned}")
            file(REMOVE "${ide_pinned}.tar")
        endif()
        set(ide_shim_source "${ide_pinned}/tools/ide/native/shim")
        foreach(ide_shim_file Cargo.toml Cargo.lock src/lib.rs)
            configure_file("shim/${ide_shim_file}" "${ide_shim_source}/${ide_shim_file}" COPYONLY)
        endforeach()
    endif()
    set(ide_shim_dir "${CMAKE_CURRENT_BINARY_DIR}/shim-target")
    set(ide_shim_library "${ide_shim_dir}/release/libreml_ide_shim.a")
    # Cargo decides what is out of date.
    add_custom_target(reml_shim_build
        COMMAND ${CMAKE_COMMAND} -E env "MACOSX_DEPLOYMENT_TARGET=${CMAKE_OSX_DEPLOYMENT_TARGET}"
            "${IDE_CARGO}" build --release --locked
            --manifest-path "${ide_shim_source}/Cargo.toml" --target-dir "${ide_shim_dir}"
        BYPRODUCTS "${ide_shim_library}"
        COMMENT "Building the Reml lexer library"
        USES_TERMINAL VERBATIM)
    add_dependencies(ide_editor reml_shim_build)
    target_compile_definitions(ide_editor PRIVATE IDE_REML_HIGHLIGHT)
    target_include_directories(ide_editor PRIVATE shim/include)
    target_link_libraries(ide_editor PRIVATE "${ide_shim_library}"
        "-framework CoreFoundation" "-framework UserNotifications" "-framework ImageIO"
        "-framework CoreGraphics" "-framework AppKit" "-framework Metal" "-framework Foundation"
        "-framework CoreServices" iconv objc)
    # Keep only what the lexer reaches, and only the frameworks that needs.
    target_link_options(ide_editor PUBLIC "LINKER:-dead_strip" "LINKER:-dead_strip_dylibs")

    # The language server comes from the same sources, as a release build.
    get_filename_component(ide_compiler "${ide_shim_source}/../../../../compiler" ABSOLUTE)
    set(ide_lsp_dir "${CMAKE_CURRENT_BINARY_DIR}/lsp-target")
    add_custom_target(reml_lsp_build ALL
        COMMAND ${CMAKE_COMMAND} -E env "MACOSX_DEPLOYMENT_TARGET=${CMAKE_OSX_DEPLOYMENT_TARGET}"
            "${IDE_CARGO}" build --release --offline --manifest-path "${ide_compiler}/frontend/Cargo.toml"
            --bin reml_frontend --target-dir "${ide_lsp_dir}"
        BYPRODUCTS "${ide_lsp_dir}/release/reml_frontend"
        COMMENT "Building the Reml language server"
        USES_TERMINAL VERBATIM)
    set(ide_lsp_default "${ide_lsp_dir}/release/reml_frontend")
endif()

if(NOT ide_lsp_default)
    get_filename_component(ide_lsp_default
        "${CMAKE_CURRENT_SOURCE_DIR}/../../../compiler/frontend/target/debug/reml_frontend" ABSOLUTE)
endif()
set(IDE_REML_LSP "${ide_lsp_default}" CACHE FILEPATH "The language server the IDE runs by default")

get_filename_component(ide_reml_cli "${CMAKE_CURRENT_SOURCE_DIR}/../../../tools/reml/target/debug/reml"
    ABSOLUTE)
set(IDE_REML_CLI "${ide_reml_cli}" CACHE FILEPATH "The reml command the IDE runs by default")

add_executable(reml-ide MACOSX_BUNDLE app/main.c app/menus.c app/context_menu.c app/tree_view.c app/box.c app/find.c app/analysis.c app/documents.c app/selftest.c app/view.c app/input.c app/settings_apply.c app/tree_sync.c app/edit_commands.c app/keys.c app/input_source.c app/vim.c app/emacs.c)
option(IDE_GAME_PREVIEW "下部ペインでゲームの固定更新と描画を試す" OFF)
if(IDE_GAME_PREVIEW)
    find_program(IDE_RUSTC rustc REQUIRED)
    get_filename_component(gui_src "${CMAKE_CURRENT_SOURCE_DIR}/../../../runtime/profiles/gui/src" ABSOLUTE)
    set(preview_lib "${CMAKE_CURRENT_BINARY_DIR}/libreml_preview.a")
    add_custom_command(OUTPUT "${preview_lib}"
        COMMAND "${IDE_RUSTC}" --edition=2021 --crate-type staticlib -C opt-level=2
                "${gui_src}/preview.rs" -o "${preview_lib}"
        DEPENDS "${gui_src}/preview.rs" "${gui_src}/game/clock.rs" "${gui_src}/game/scene.rs"
                "${gui_src}/frame.rs" "${gui_src}/frame/commands.rs" "${gui_src}/frame/resources.rs"
        VERBATIM)
    target_sources(reml-ide PRIVATE app/game_preview.c "${preview_lib}")
    target_link_libraries(reml-ide PRIVATE "${preview_lib}")
    target_compile_definitions(reml-ide PRIVATE IDE_GAME_PREVIEW)
    if(BUILD_TESTING)
        add_test(NAME ide_game_preview COMMAND reml-ide --game-preview test)
        set_tests_properties(ide_game_preview PROPERTIES TIMEOUT 15)
    endif()
endif()
target_compile_definitions(reml-ide PRIVATE IDE_REML_CLI="${IDE_REML_CLI}" IDE_REML_LSP="${IDE_REML_LSP}")
target_link_libraries(reml-ide PRIVATE ide_editor uicomponents::core windowhost::windowhost libcocoa::libcocoa
    filedialogbridge::filedialogbridge "-framework ImageIO" "-framework Carbon")
set_target_properties(reml-ide PROPERTIES
    MACOSX_BUNDLE_BUNDLE_NAME "Reml IDE"
    MACOSX_BUNDLE_GUI_IDENTIFIER "dev.reml.ide.native"
    BUILD_RPATH "${RESKIA_BUILD_DIR}")

if(BUILD_TESTING)
    add_executable(ide_editor_test tests/editor_test.c)
    target_link_libraries(ide_editor_test PRIVATE ide_editor)
    set_target_properties(ide_editor_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_editor COMMAND ide_editor_test)
    add_executable(ide_tabs_test tests/tabs_test.c)
    target_link_libraries(ide_tabs_test PRIVATE ide_editor)
    set_target_properties(ide_tabs_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_tabs COMMAND ide_tabs_test)
    add_executable(ide_session_test tests/session_test.c)
    target_link_libraries(ide_session_test PRIVATE ide_editor)
    set_target_properties(ide_session_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_session COMMAND ide_session_test)
    add_executable(ide_finder_test tests/finder_test.c)
    target_link_libraries(ide_finder_test PRIVATE ide_editor)
    target_include_directories(ide_finder_test PRIVATE app)
    set_target_properties(ide_finder_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_finder COMMAND ide_finder_test)

    add_executable(ide_fileops_test tests/fileops_test.c)
    target_link_libraries(ide_fileops_test PRIVATE ide_editor)
    target_include_directories(ide_fileops_test PRIVATE app)
    set_target_properties(ide_fileops_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_fileops COMMAND ide_fileops_test)

    add_executable(ide_pathset_test tests/pathset_test.c)
    target_link_libraries(ide_pathset_test PRIVATE ide_editor)
    target_include_directories(ide_pathset_test PRIVATE app)
    set_target_properties(ide_pathset_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_pathset COMMAND ide_pathset_test)

    add_executable(ide_tree_model_test tests/tree_model_test.c)
    target_link_libraries(ide_tree_model_test PRIVATE ide_editor)
    target_include_directories(ide_tree_model_test PRIVATE app)
    set_target_properties(ide_tree_model_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_tree_model COMMAND ide_tree_model_test)

    add_executable(ide_vim_test tests/vim_test.c app/vim.c)
    target_include_directories(ide_vim_test PRIVATE app)
    add_test(NAME ide_vim COMMAND ide_vim_test ${CMAKE_CURRENT_SOURCE_DIR}/tests/vim_golden.txt)

    add_executable(ide_emacs_test tests/emacs_test.c app/emacs.c)
    target_include_directories(ide_emacs_test PRIVATE app)
    add_test(NAME ide_emacs COMMAND ide_emacs_test)
    add_executable(ide_file_test tests/file_test.c)
    target_link_libraries(ide_file_test PRIVATE ide_editor)
    target_include_directories(ide_file_test PRIVATE app)
    add_test(NAME ide_file COMMAND ide_file_test)
    add_executable(ide_task_test tests/task_test.c)
    target_link_libraries(ide_task_test PRIVATE ide_editor)
    target_include_directories(ide_task_test PRIVATE app)
    set_target_properties(ide_task_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_task COMMAND ide_task_test)
    set_tests_properties(ide_task PROPERTIES TIMEOUT 60)
    add_executable(ide_views_test tests/views_test.c)
    target_link_libraries(ide_views_test PRIVATE ide_editor)
    target_include_directories(ide_views_test PRIVATE app)
    set_target_properties(ide_views_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_views COMMAND ide_views_test)
    add_executable(ide_disk_test tests/disk_test.c)
    target_link_libraries(ide_disk_test PRIVATE ide_editor)
    target_include_directories(ide_disk_test PRIVATE app)
    set_target_properties(ide_disk_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_disk COMMAND ide_disk_test)
    set_tests_properties(ide_disk PROPERTIES TIMEOUT 60)
    add_executable(ide_settings_test tests/settings_test.c)
    target_link_libraries(ide_settings_test PRIVATE ide_editor)
    target_include_directories(ide_settings_test PRIVATE app)
    set_target_properties(ide_settings_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_settings COMMAND ide_settings_test)
    set_tests_properties(ide_settings PROPERTIES TIMEOUT 60)
    add_executable(ide_lsp_test tests/lsp_test.c)
    target_link_libraries(ide_lsp_test PRIVATE ide_editor)
    target_include_directories(ide_lsp_test PRIVATE app)
    set_target_properties(ide_lsp_test PROPERTIES BUILD_RPATH "${RESKIA_BUILD_DIR}")
    add_test(NAME ide_lsp COMMAND ide_lsp_test "${IDE_REML_LSP}")
    set_tests_properties(ide_lsp PROPERTIES TIMEOUT 60 SKIP_RETURN_CODE 77)
endif()
