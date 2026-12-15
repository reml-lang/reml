set(LIBCOCOA_SOURCES
    common/objc_utils.c
    common/native.c
    appkit/application.c
    appkit/interface.m
    appkit/canvas.m
    appkit/lifecycle.c
    appkit/window.c
    appkit/workspace.c
    appkit/recent_documents.c
    appkit/workspace_open.m
    appkit/windows.m
    appkit/view.c
    appkit/box.c
    appkit/scroll_view.c
    appkit/stack_view.c
    appkit/grid_view.m
    appkit/grid_view_options.c
    appkit/split_view.c
    appkit/tab_view.c
    appkit/table_view.c
    appkit/control.c
    appkit/drawing.c
    appkit/raster_view.m
    appkit/drawing_text.m
    appkit/editor_view.m
    appkit/input_view.m
    appkit/entry_commands.m
    appkit/text_field.c
    appkit/secure_entry.c
    appkit/text_editor.c
    appkit/text_observers.c
    appkit/search_field.c
    appkit/text_input_client.m
    appkit/text_layout.m
    appkit/button.c
    appkit/popup_button.c
    appkit/popover.c
    appkit/color_well.c
    appkit/image_view.c
    appkit/file_drop.c
    appkit/progress_indicator.c
    appkit/level_indicator.c
    appkit/date_picker.c
    appkit/path_control.c
    appkit/slider.c
    appkit/stepper.c
    appkit/segmented_control.c
    appkit/alert.c
    appkit/menu.c
    appkit/context_menu.c
    appkit/open_panel.c
    appkit/pasteboard.c
    appkit/panels.m
    appkit/watch.c
    appkit/preference_tabs.m
    appkit/appearance.m
    appkit/save_panel.c
    foundation/preferences.c
    foundation/file_info.c
    foundation/url.c
)

add_library(libcocoa STATIC ${LIBCOCOA_SOURCES})
add_library(libcocoa::libcocoa ALIAS libcocoa)

add_library(darwin_files STATIC darwin/files.c)
add_library(libcocoa::darwin_files ALIAS darwin_files)
set_target_properties(darwin_files PROPERTIES OUTPUT_NAME cocoa_darwin_files)
target_include_directories(darwin_files PUBLIC
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/../include>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>
)

target_include_directories(libcocoa
    PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/../include>
        $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>
)

target_link_libraries(libcocoa PUBLIC
    "-framework Cocoa"
    "-framework QuartzCore"
    "-weak_framework UniformTypeIdentifiers"
    "-lobjc"
)
target_compile_options(libcocoa PRIVATE "$<$<COMPILE_LANGUAGE:OBJC>:-fobjc-arc>")

set_target_properties(libcocoa PROPERTIES
    OUTPUT_NAME "cocoa"
    VERSION ${PROJECT_VERSION}
    SOVERSION 1
)
