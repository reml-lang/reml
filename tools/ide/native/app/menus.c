#include "app_state.h"
#include "app_services.h"

/* The menu bar: what each menu holds, and the keys that reach it. */

void install_menus(app_state *app)
{
    libcocoa_menu_application_command("設定…", ",", menu_settings, NULL, app);
    /* Each menu is in groups, with a separator between them. */
    libcocoa_menu_command("ファイル", "新規", "n", menu_new, NULL, app);
    libcocoa_menu_command("ファイル", "開く…", "o", menu_open, NULL, app);
    libcocoa_menu_command("ファイル", "フォルダを開く…", "O", menu_open_folder, NULL, app);
    libcocoa_menu_command("ファイル", "フォルダ内のファイルを開く…", "p", menu_open_file, NULL, app);
    libcocoa_menu_separator("ファイル");
    libcocoa_menu_command("ファイル", "保存", "s", menu_save, NULL, app);
    libcocoa_menu_command("ファイル", "別名で保存…", "S", menu_save_as, NULL, app);
    libcocoa_menu_command("ファイル", "ディスクから読み直す", "", menu_reload, can_reload, app);
    libcocoa_menu_separator("ファイル");
    libcocoa_menu_command("ファイル", "タブを閉じる", "w", menu_close_tab, NULL, app);

    libcocoa_menu_responder_action("編集", "取り消す", "z", "undo:");
    libcocoa_menu_responder_action("編集", "やり直す", "Z", "redo:");
    libcocoa_menu_separator("編集");
    libcocoa_menu_responder_action("編集", "カット", "x", "cut:");
    libcocoa_menu_responder_action("編集", "コピー", "c", "copy:");
    libcocoa_menu_responder_action("編集", "ペースト", "v", "paste:");
    libcocoa_menu_responder_action("編集", "すべてを選択", "a", "selectAll:");
    libcocoa_menu_separator("編集");
    libcocoa_menu_command("編集", "検索…", "f", menu_find, NULL, app);
    libcocoa_menu_command_modified("編集", "置換…", "f", LIBCOCOA_MODIFIER_OPTION, menu_replace, NULL, app);
    libcocoa_menu_command("編集", "次を検索", "g", menu_find_next, NULL, app);
    libcocoa_menu_command("編集", "前を検索", "G", menu_find_previous, NULL, app);
    libcocoa_menu_command("編集", "選択部分を検索に使う", "e", menu_use_selection, NULL, app);
    libcocoa_menu_command("編集", "フォルダ内を検索…", "F", menu_search_folder, NULL, app);
    libcocoa_menu_separator("編集");
    libcocoa_menu_command_modified("編集", "行へ移動…", "g", LIBCOCOA_MODIFIER_CONTROL, menu_go_to_line, NULL, app);
    libcocoa_menu_command_modified("編集", "定義へ移動", "j", LIBCOCOA_MODIFIER_CONTROL, menu_definition, can_ask, app);
    libcocoa_menu_command_modified("編集", "移動前の位置に戻る", "-", LIBCOCOA_MODIFIER_CONTROL, menu_back,
                                   can_go_back, app);
    libcocoa_menu_separator("編集");
    libcocoa_menu_command("編集", "補完候補", "i", menu_suggest, NULL, app);
    libcocoa_menu_command("編集", "文書を整形（⇧⌥F）", "", menu_format, can_ask, app);
    libcocoa_menu_separator("編集");
    libcocoa_menu_command("編集", "次の一致を選択に追加", "d", menu_add_occurrence, NULL, app);
    libcocoa_menu_command("編集", "行コメントの切り替え", "/", menu_comment, can_comment, app);
    libcocoa_menu_command("編集", "字下げ", "]", menu_indent, NULL, app);
    libcocoa_menu_command("編集", "字下げ解除", "[", menu_outdent, NULL, app);
    libcocoa_menu_separator("編集");
    /* The menu only offers Command keys, so these are read as key presses. */
    libcocoa_menu_command("編集", "行を上へ移動（⌥↑）", "", menu_move_up, NULL, app);
    libcocoa_menu_command("編集", "行を下へ移動（⌥↓）", "", menu_move_down, NULL, app);
    libcocoa_menu_command("編集", "行を上へ複製（⇧⌥↑）", "", menu_copy_up, NULL, app);
    libcocoa_menu_command("編集", "行を下へ複製（⇧⌥↓）", "", menu_copy_down, NULL, app);

    libcocoa_menu_command_modified("表示", "ファイル一覧の表示／非表示", "0", LIBCOCOA_MODIFIER_OPTION,
                                   menu_toggle_tree, NULL, app);
    libcocoa_menu_command("表示", "ファイル一覧にフォーカス", "E", menu_focus_tree, NULL, app);
    libcocoa_menu_command("表示", "行番号の表示／非表示", "", menu_toggle_line_numbers, NULL, app);
    libcocoa_menu_command("表示", "ファイル一覧を更新", "", menu_refresh_tree, NULL, app);
    libcocoa_menu_separator("表示");
    libcocoa_menu_command("表示", "文字を拡大", "+", menu_zoom_in, NULL, app);
    libcocoa_menu_command("表示", "文字を拡大（⌘=）", "=", menu_zoom_in, NULL, app);
    libcocoa_menu_command("表示", "文字を縮小", "-", menu_zoom_out, NULL, app);
    libcocoa_menu_command("表示", "文字サイズを既定に戻す", "0", menu_zoom_reset, NULL, app);
    libcocoa_menu_separator("表示");
    /* The arrow keys, so that the layout of the brackets does not matter. */
    libcocoa_menu_command_modified("表示", "次のタブ", "\xef\x9c\x83", LIBCOCOA_MODIFIER_OPTION,
                                   menu_next_tab, NULL, app);
    libcocoa_menu_command_modified("表示", "前のタブ", "\xef\x9c\x82", LIBCOCOA_MODIFIER_OPTION,
                                   menu_previous_tab, NULL, app);

    libcocoa_menu_command("ファイル一覧", "新しいファイル…", "", menu_tree_new_file, NULL, app);
    libcocoa_menu_command("ファイル一覧", "新しいフォルダ…", "", menu_tree_new_folder, NULL, app);
    libcocoa_menu_separator("ファイル一覧");
    libcocoa_menu_command("ファイル一覧", "名前の変更…", "", menu_tree_rename, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "複製", "", menu_tree_duplicate, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "削除…", "", menu_tree_delete, can_tree_item, app);
    libcocoa_menu_separator("ファイル一覧");
    libcocoa_menu_command("ファイル一覧", "切り取り", "", menu_tree_cut, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "コピー", "", menu_tree_copy, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "貼り付け", "", menu_tree_paste, can_tree_paste, app);
    libcocoa_menu_separator("ファイル一覧");
    libcocoa_menu_command("ファイル一覧", "パスをコピー", "", menu_tree_copy_path, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "相対パスをコピー", "", menu_tree_copy_relative, can_tree_item, app);
    libcocoa_menu_command("ファイル一覧", "Finder で表示", "", menu_tree_reveal, can_tree_item, app);
    libcocoa_menu_separator("ファイル一覧");
    libcocoa_menu_command("ファイル一覧", "フォルダ内を検索…", "", menu_tree_search, NULL, app);

    libcocoa_menu_command("実行", "実行", "r", menu_run, NULL, app);
    libcocoa_menu_command("実行", "チェック", "b", menu_check, NULL, app);
    libcocoa_menu_command("実行", "停止", ".", menu_stop, can_stop, app);
    libcocoa_menu_separator("実行");
    libcocoa_menu_command("実行", "出力の表示／非表示", "j", menu_toggle_panel, NULL, app);
    libcocoa_menu_separator("実行");
    libcocoa_menu_command("実行", "次の問題へ", "'", menu_next_problem, analysing, app);
}
