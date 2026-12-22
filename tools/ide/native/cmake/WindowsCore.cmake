# Windows: the parts of the IDE that need neither a window nor Reskia, with
# their tests. The application itself does not build yet.

set(CMAKE_C_STANDARD 17)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)
include(CTest)
add_compile_definitions(_CRT_SECURE_NO_WARNINGS _CRT_NONSTDC_NO_WARNINGS UNICODE _UNICODE)

set(ide_libraries "${CMAKE_CURRENT_SOURCE_DIR}/../../../libraries/native/libraries")
set(ATOMICWRITE_BUILD_EXAMPLES OFF)
add_subdirectory(lib/textbuffer)
block()
    set(BUILD_TESTING OFF)
    add_subdirectory("${ide_libraries}/libatomicwrite" deps/libatomicwrite EXCLUDE_FROM_ALL)
endblock()

add_library(ide_core STATIC app/platform_win32.c app/platform/win32.c app/platform/win32_input_source.c app/file.c app/fileops.c app/pathset.c app/tree_model.c)
target_include_directories(ide_core PUBLIC app)
target_link_libraries(ide_core PUBLIC textbuffer PRIVATE atomicwrite::atomicwrite user32 shell32 ole32 windowscodecs imm32 advapi32)

if(BUILD_TESTING)
    foreach(name file fileops pathset tree_model platform_win32)
        add_executable(ide_${name}_test tests/${name}_test.c)
        target_link_libraries(ide_${name}_test PRIVATE ide_core)
        add_test(NAME ide_${name} COMMAND ide_${name}_test)
    endforeach()

    add_executable(ide_vim_test tests/vim_test.c app/vim.c)
    target_include_directories(ide_vim_test PRIVATE app)
    add_test(NAME ide_vim COMMAND ide_vim_test ${CMAKE_CURRENT_SOURCE_DIR}/tests/vim_golden.txt)

    add_executable(ide_emacs_test tests/emacs_test.c app/emacs.c)
    target_include_directories(ide_emacs_test PRIVATE app)
    add_test(NAME ide_emacs COMMAND ide_emacs_test)
endif()

# The editor, the tabs and the lists need Reskia for text. Give RESKIA_BUILD_DIR
# (where libreskia.dll is) and RESKIA_SOURCE_DIR to build them as well.
if(RESKIA_BUILD_DIR)
    include(cmake/WindowsEditor.cmake)
endif()
