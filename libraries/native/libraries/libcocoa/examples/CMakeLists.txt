add_executable(minimal_window minimal_window.c)
target_link_libraries(minimal_window PRIVATE libcocoa)

add_executable(simple_window simple_window.c)
target_link_libraries(simple_window PRIVATE libcocoa)

add_executable(button_example button_example.c)
target_link_libraries(button_example PRIVATE libcocoa)

add_executable(button_options button_options.c)
target_link_libraries(button_options PRIVATE libcocoa)

add_executable(label_options label_options.c)
target_link_libraries(label_options PRIVATE libcocoa)

add_executable(stack_layout stack_layout.c)
target_link_libraries(stack_layout PRIVATE libcocoa)

add_executable(layout_priorities layout_priorities.c)
target_link_libraries(layout_priorities PRIVATE libcocoa)

add_executable(checkbox_options checkbox_options.c)
target_link_libraries(checkbox_options PRIVATE libcocoa)

add_executable(window_details window_details.c)
target_link_libraries(window_details PRIVATE libcocoa)

add_executable(window_zoom window_zoom.c)
target_link_libraries(window_zoom PRIVATE libcocoa)

add_executable(grid_form grid_form.c)
add_executable(grid_layout grid_layout.c)
target_link_libraries(grid_form PRIVATE libcocoa)

add_executable(packing_slip packing_slip.c)
target_link_libraries(packing_slip PRIVATE libcocoa)
target_link_libraries(grid_layout PRIVATE libcocoa)

add_executable(color_sample color_sample.c)
target_link_libraries(color_sample PRIVATE libcocoa)

add_executable(image_preview image_preview.c)
target_link_libraries(image_preview PRIVATE libcocoa)

add_executable(system_symbol system_symbol.c)
target_link_libraries(system_symbol PRIVATE libcocoa)

add_executable(image_zoom image_zoom.c)
target_link_libraries(image_zoom PRIVATE libcocoa)

add_executable(recent_preview MACOSX_BUNDLE recent_preview.c)
target_link_libraries(recent_preview PRIVATE libcocoa)
set_target_properties(recent_preview PROPERTIES MACOSX_BUNDLE_GUI_IDENTIFIER org.libcocoa.recent-preview)

add_executable(file_icon file_icon.c)
target_link_libraries(file_icon PRIVATE libcocoa)

add_executable(file_details file_details.c)
target_link_libraries(file_details PRIVATE libcocoa)

add_executable(drop_image drop_image.c)
target_link_libraries(drop_image PRIVATE libcocoa)

add_executable(popup_choices popup_choices.c)
target_link_libraries(popup_choices PRIVATE libcocoa)

add_executable(progress_meter progress_meter.c)
target_link_libraries(progress_meter PRIVATE libcocoa)

add_executable(spinner_status spinner_status.c)
target_link_libraries(spinner_status PRIVATE libcocoa)

add_executable(capacity_level capacity_level.c)
target_link_libraries(capacity_level PRIVATE libcocoa)

add_executable(date_choice date_choice.c)
target_link_libraries(date_choice PRIVATE libcocoa)

add_executable(path_components path_components.c)
target_link_libraries(path_components PRIVATE libcocoa)

add_executable(slider_progress slider_progress.c)
target_link_libraries(slider_progress PRIVATE libcocoa)

add_executable(stepper_quantity stepper_quantity.c)
target_link_libraries(stepper_quantity PRIVATE libcocoa)

add_executable(quantity_settings quantity_settings.c)
target_link_libraries(quantity_settings PRIVATE libcocoa)

add_executable(segment_units segment_units.c)
target_link_libraries(segment_units PRIVATE libcocoa)

add_executable(text_input text_input.c)
target_link_libraries(text_input PRIVATE libcocoa)

add_executable(masked_entry masked_entry.c)
target_link_libraries(masked_entry PRIVATE libcocoa)

add_executable(window_appearance window_appearance.c)
target_link_libraries(window_appearance PRIVATE libcocoa)

add_executable(edit_history edit_history.c)
target_link_libraries(edit_history PRIVATE libcocoa)

add_executable(text_selection text_selection.c)
target_link_libraries(text_selection PRIVATE libcocoa)

add_executable(text_file text_file.c)
target_link_libraries(text_file PRIVATE libcocoa)

add_executable(editor_options editor_options.c)
target_link_libraries(editor_options PRIVATE libcocoa)

add_executable(table_rows table_rows.c)
target_link_libraries(table_rows PRIVATE libcocoa)

add_executable(table_style table_style.c)
target_link_libraries(table_style PRIVATE libcocoa)

add_executable(search_rows search_rows.c)
target_link_libraries(search_rows PRIVATE libcocoa)

add_executable(split_details split_details.c)
target_link_libraries(split_details PRIVATE libcocoa)

add_executable(tabbed_views tabbed_views.c)
target_link_libraries(tabbed_views PRIVATE libcocoa)

add_executable(scroll_landmarks scroll_landmarks.c)
target_link_libraries(scroll_landmarks PRIVATE libcocoa)

add_executable(scroll_catalog scroll_catalog.c)
target_link_libraries(scroll_catalog PRIVATE libcocoa)

add_executable(inset_view inset_view.c)
target_link_libraries(inset_view PRIVATE libcocoa)

add_executable(pasteboard_text pasteboard_text.c)
target_link_libraries(pasteboard_text PRIVATE libcocoa)

add_executable(pasteboard_files pasteboard_files.c)
target_link_libraries(pasteboard_files PRIVATE libcocoa)

add_executable(open_location open_location.c)
target_link_libraries(open_location PRIVATE libcocoa)

add_executable(open_in_app open_in_app.c)
target_link_libraries(open_in_app PRIVATE libcocoa)

add_executable(preference_text preference_text.c)
target_link_libraries(preference_text PRIVATE libcocoa)

add_executable(open_file open_file.c)
target_link_libraries(open_file PRIVATE libcocoa)

add_executable(choose_save_path choose_save_path.c)
target_link_libraries(choose_save_path PRIVATE libcocoa)

add_executable(file_sheets MACOSX_BUNDLE file_sheets.c)
target_link_libraries(file_sheets PRIVATE libcocoa)
set_target_properties(file_sheets PROPERTIES MACOSX_BUNDLE_GUI_IDENTIFIER org.libcocoa.file-sheets)
