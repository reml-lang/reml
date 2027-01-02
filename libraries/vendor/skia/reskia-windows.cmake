# 固定版の skia を CMAKE_PROJECT_INCLUDE で構成する。内部 C++ ABI を DLL の外に出さない。
if(NOT PROJECT_NAME STREQUAL "reskia" OR NOT WIN32)
    return()
endif()
set(CMAKE_CXX_STANDARD 20)
# 固定版の source は Windows で未実装。別途構築した静的版だけを使う。
if(NOT RESKIA_DEPS_MODE STREQUAL "prebuilt" OR NOT IS_ABSOLUTE "${RESKIA_THIRD_PARTY_PREFIX}")
    message(FATAL_ERROR "Windows 用の prebuilt と RESKIA_THIRD_PARTY_PREFIX の絶対パスが必要です")
endif()
function(reml_static name)
    find_library(${name} NAMES ${ARGN} PATHS "${RESKIA_THIRD_PARTY_PREFIX}/lib"
        NO_DEFAULT_PATH NO_CMAKE_FIND_ROOT_PATH REQUIRED)
endfunction()
reml_static(_lib_zlib zs zlibstatic z)
reml_static(_lib_png libpng18_static png18)
reml_static(_lib_jpeg jpeg-static jpeg)
reml_static(_lib_webp webp libwebp)
reml_static(_lib_webpdemux webpdemux libwebpdemux)
reml_static(_lib_webpmux webpmux libwebpmux)
reml_static(_lib_sharpyuv sharpyuv libsharpyuv)
reml_static(_lib_expat libexpatMD expat libexpat)
add_subdirectory(modules/skcms "${CMAKE_BINARY_DIR}/_deps/skcms")
# CPU の最低条件に AVX2 や AVX-512 を追加しない。
target_compile_definitions(skcms PRIVATE SKCMS_DISABLE_HSW SKCMS_DISABLE_SKX)

function(reml_windows_reskia)
    # ANGLE が D3D11 に変換するため、Skia 自身の D3D12 は組み込まない。
    get_target_property(files reskia SOURCES)
    list(FILTER files EXCLUDE REGEX "(^|/)src/gpu/ganesh/d3d/|(^|/)capi/sk_svg_types[.]cpp$")
    if(MINGW)
        # Zig 0.14.1 付属の MinGW では Windows SDK の C++ オーバーロードがない。
        # 固定版の作業用コピーだけに、同じ COM メソッドの明示的な引数を渡す。
        set(dw "src/ports/SkScalerContext_win_dw.cpp")
        file(SHA256 "${CMAKE_CURRENT_SOURCE_DIR}/${dw}" hash)
        if(NOT hash STREQUAL "f167f07c33808eeb06e527905ea6a5b61e22dc9803543f4e2428375867d96c71")
            message(FATAL_ERROR "MinGW 用の DirectWrite 呼び出しを再確認してください")
        endif()
        file(READ "${CMAKE_CURRENT_SOURCE_DIR}/${dw}" text)
        foreach(element childElement sourceElement backdropElement)
            foreach(method MoveToFirstChild MoveToNextSibling)
                string(REPLACE "${method}(&${element})"
                    "${method}(&${element}, sizeof(${element}))" text "${text}")
            endforeach()
        endforeach()
        string(REPLACE "&paintElement, &clipBox" "&paintElement, sizeof(paintElement), &clipBox" text "${text}")
        string(REPLACE "GetGlyphImageFormats(glyph." "GetGlyphImageFormats_(glyph." text "${text}")
        set(color "dw_color_from(SkColor4f::FromColor(fRec.fForegroundColor))")
        string(REPLACE "paintReader->SetTextColor(${color});"
            "const auto textColor = ${color}; paintReader->SetTextColor(&textColor);" text "${text}")
        set(copy "${CMAKE_BINARY_DIR}/SkScalerContext_win_dw.cpp")
        file(CONFIGURE OUTPUT "${copy}" CONTENT "${text}" @ONLY)
        list(REMOVE_ITEM files "${dw}")
        list(APPEND files "${copy}")
    endif()
    set_property(TARGET reskia PROPERTY SOURCES "${files}")
    target_compile_definitions(reskia PRIVATE XML_STATIC)
    target_link_libraries(reskia "${_lib_expat}" "${_lib_sharpyuv}")
    target_sources(reskia PRIVATE "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../../native/libraries/libdraw/src/directwrite.cpp")
    target_include_directories(reskia PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
    target_link_libraries(reskia dwrite ole32 windowscodecs)
    # libdraw で参照する C API だけを公開する。DirectWrite の変換は dllexport で指定済み。
    set(ganesh_exports "")
    if(RESKIA_ENABLE_GPU_GLES)
        set(ganesh_exports [=[
    GrDirectContext_abandoned
    GrDirectContext_flushAndSubmitWithResult
    GrDirectContext_resetContext
    Reskia_DirectContext_Abandon
    Reskia_DirectContext_Release
    Reskia_GaneshContext_MakeGLES
    Reskia_GaneshSurface_WrapGLFramebuffer
    SkCanvas_clearColor
    reskia_surface_borrow_from_handle
]=])
    endif()
    configure_file("${CMAKE_CURRENT_FUNCTION_LIST_DIR}/reskia-windows.def.in"
        "${CMAKE_BINARY_DIR}/reskia.def" @ONLY)
    target_sources(reskia PRIVATE "${CMAKE_BINARY_DIR}/reskia.def")
    set_target_properties(reskia PROPERTIES IMPORT_PREFIX "lib")
endfunction()
cmake_language(DEFER CALL reml_windows_reskia)
