# 固定版 ANGLE のデスクトップ用バックエンドを一つだけ組み込む。
cmake_minimum_required(VERSION 3.24)
project(reml_angle LANGUAGES C CXX)
set(wayland FALSE)
if(APPLE AND CMAKE_OSX_ARCHITECTURES STREQUAL "arm64")
    enable_language(OBJCXX)
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND CMAKE_SYSTEM_PROCESSOR STREQUAL "aarch64")
    set(wayland TRUE)
    set(CMAKE_POSITION_INDEPENDENT_CODE TRUE)
elseif(NOT (WIN32 AND MINGW AND CMAKE_SYSTEM_PROCESSOR STREQUAL "x86_64"))
    message(FATAL_ERROR "macOS arm64、Linux arm64 または Windows x86_64 MinGW を指定してください")
endif()
set(revision c5bf49e78850a5335a8fa2a7bfb53b559fbfc927)
set(src "${inputs}/src")
set(zlib "${inputs}/zlib/google")
# 固定した GN ファイルに含まれる直接のリスト定義を選ぶ。OS 固有の追加分は下で指定。
function(select_sources group base gni)
    file(READ "${base}/${gni}" text)
    set(names "${${group}}")
    foreach(key IN LISTS ARGN)
        string(REGEX MATCH "\n[ ]*${key}[ \n]*=[ \n]*(libangle_common_headers [+] )?\\[([^]]*)\\]" match "${text}")
        string(REGEX MATCHALL "[a-zA-Z0-9_./-]+[.](cc|cpp|mm|c)\"" files "${CMAKE_MATCH_2}")
        if(NOT files)
            message(FATAL_ERROR "${key} のソースがありません")
        endif()
        foreach(file IN LISTS files)
            string(REPLACE "\"" "" file "${file}")
            list(APPEND names "${base}/${file}")
        endforeach()
    endforeach()
    set(${group} "${names}" PARENT_SCOPE)
endfunction()
select_sources(common "${src}" src/libGLESv2.gni libangle_common_sources xxhash_sources)
list(APPEND common "${src}/src/common/backtrace_utils_noop.cpp")
select_sources(gl "${src}" src/libGLESv2.gni libangle_common_shader_state_sources
    libangle_image_util_sources libangle_gpu_info_util_sources
    libangle_sources libglesv2_entry_point_sources libglesv2_sources)
select_sources(gl "${src}" src/compiler.gni angle_translator_sources
    angle_translator_essl_symbol_table_sources angle_preprocessor_sources)
if(APPLE)
    set(metal "${src}/src/libANGLE/renderer/metal")
    list(APPEND common
        "${src}/src/common/apple_platform_utils.mm"
        "${src}/src/common/system_utils_apple.cpp"
        "${src}/src/common/system_utils_mac.cpp"
        "${src}/src/common/system_utils_posix.cpp"
        "${src}/src/common/gl/cgl/FunctionsCGL.cpp")
    select_sources(gl "${src}" src/libGLESv2.gni libangle_gpu_info_util_mac_sources libangle_mac_sources)
    select_sources(gl "${src}" src/compiler.gni angle_translator_lib_msl_sources)
    select_sources(gl "${metal}" metal_backend.gni metal_backend_sources)
elseif(wayland)
    list(APPEND common "${src}/src/common/system_utils_linux.cpp" "${src}/src/common/system_utils_posix.cpp")
    select_sources(gl "${src}" src/libGLESv2.gni libangle_gpu_info_util_linux_sources libangle_gpu_info_util_vulkan_sources)
    select_sources(gl "${src}" src/compiler.gni angle_translator_lib_spirv_sources
        angle_translator_glsl_base_sources angle_translator_glsl_and_vulkan_base_sources)
    set(vk "${src}/src/libANGLE/renderer/vulkan")
    select_sources(gl "${vk}" vulkan_backend.gni vulkan_backend_sources vulkan_backend_dma_buf_sources)
    set_source_files_properties("${vk}/vk_mem_alloc_wrapper.cpp" PROPERTIES
        COMPILE_OPTIONS "-Wno-nullability-completeness"
        COMPILE_DEFINITIONS "VMA_IMPLEMENTATION;VMA_STATIC_VULKAN_FUNCTIONS=0;VMA_DYNAMIC_VULKAN_FUNCTIONS=0")
    # 通常の ICD だけを使い、モックのパスは指定しない。
    set_source_files_properties("${src}/src/common/vulkan/vulkan_icd.cpp" PROPERTIES
        COMPILE_DEFINITIONS "ANGLE_VK_MOCK_ICD_JSON=\"\"")
    set(wl "${vk}/linux/wayland")
    if(EXISTS "${inputs}/wayland-1.22")
        set(wl "${inputs}/wayland-1.22")
    endif()
    list(APPEND gl
        "${src}/src/common/linux/dma_buf_utils.cpp"
        "${src}/src/common/spirv/angle_spirv_utils.cpp"
        "${src}/src/common/spirv/spirv_instruction_builder_autogen.cpp"
        "${src}/src/common/spirv/spirv_instruction_parser_autogen.cpp"
        "${src}/src/common/vulkan/libvulkan_loader.cpp"
        "${src}/src/common/vulkan/vulkan_icd.cpp"
        "${src}/src/third_party/volk/volk.c"
        "${vk}/vk_mem_alloc_wrapper.cpp"
        "${wl}/DisplayVkWayland.cpp"
        "${wl}/WindowSurfaceVkWayland.cpp")
else()
    set(d3d "${src}/src/libANGLE/renderer/d3d")
    list(APPEND common "${src}/src/common/system_utils_win.cpp" "${src}/src/common/system_utils_win32.cpp")
    select_sources(gl "${src}" src/libGLESv2.gni libangle_gpu_info_util_win_sources)
    select_sources(gl "${src}" src/compiler.gni angle_translator_hlsl_sources)
    select_sources(gl "${d3d}" d3d_backend.gni d3d_shared_sources d3d11_backend_sources)
    list(APPEND gl
        "${d3d}/d3d11/win32/NativeWindow11Win32.cpp"
        "${src}/src/libANGLE/renderer/dxgi_format_map_autogen.cpp"
        "${src}/src/libANGLE/renderer/dxgi_support_table_autogen.cpp")
    set_source_files_properties("${src}/src/libGLESv2/libGLESv2_autogen.cpp" PROPERTIES COMPILE_DEFINITIONS "GL_APICALL=;GL_API=")
endif()
list(APPEND gl
    "${src}/src/common/angle_version_info.cpp"
    "${src}/src/image_util/AstcDecompressorNoOp.cpp"
    "${src}/src/libANGLE/capture/FrameCapture_mock.cpp"
    "${src}/src/libANGLE/capture/serialize_mock.cpp")
select_sources(egl "${src}" src/libGLESv2.gni libegl_sources)
list(APPEND egl "${src}/src/libEGL/egl_loader_autogen.cpp")

string(SUBSTRING "${revision}" 0 12 short_id)
file(CONFIGURE OUTPUT angle_commit.h CONTENT [=[
#define ANGLE_COMMIT_HASH "@short_id@"
#define ANGLE_COMMIT_HASH_SIZE 12
#define ANGLE_COMMIT_DATE "2026-08-17 18:31:35 +0000"
#define ANGLE_COMMIT_POSITION 0
]=] @ONLY)
# シェーダーキャッシュの識別子にソース版とビルド定義を含める。
file(SHA256 "${CMAKE_CURRENT_LIST_FILE}" recipe)
string(SHA256 key "${revision}:${recipe}")
string(SUBSTRING "${key}" 0 32 program_version)
file(CONFIGURE OUTPUT ANGLEShaderProgramVersion.h CONTENT [=[
#define ANGLE_PROGRAM_VERSION "@program_version@"
#define ANGLE_PROGRAM_VERSION_HASH_SIZE 16
]=] @ONLY)
set(CMAKE_CXX_STANDARD 20)
include_directories("${src}/include" "${src}/src" "${src}/src/common/base"
    "${src}/src/common/third_party/xxhash" "${CMAKE_CURRENT_BINARY_DIR}" "${zlib}")
add_compile_definitions(ANGLE_CAPTURE_ENABLED=0
    GL_GLES_PROTOTYPES=1 EGL_EGL_PROTOTYPES=1 GL_GLEXT_PROTOTYPES EGL_EGLEXT_PROTOTYPES)
# 実行物に構築機のディレクトリを埋め込まない。
add_compile_options("-ffile-prefix-map=${inputs}=angle" "-ffile-prefix-map=${CMAKE_CURRENT_BINARY_DIR}=generated")
if(APPLE)
    add_compile_definitions(ANGLE_ENABLE_METAL)
    set(CMAKE_OBJCXX_STANDARD 20)
elseif(wayland)
    include_directories("${inputs}/Vulkan-Headers/include" "${inputs}/vma"
        "${inputs}/SPIRV-Headers/include" "${inputs}/SPIRV-Tools/include" "${src}/src/third_party/volk")
    add_compile_definitions(ANGLE_ENABLE_VULKAN ANGLE_USE_WAYLAND VK_USE_PLATFORM_WAYLAND_KHR
        ANGLE_ENABLE_CRC_FOR_PIPELINE_CACHE ANGLE_USE_CUSTOM_LIBVULKAN ANGLE_SHARED_LIBVULKAN=1
        ANGLE_USE_CUSTOM_VULKAN_OUTSIDE_RENDER_PASS_CMD_BUFFERS=1 ANGLE_USE_CUSTOM_VULKAN_RENDER_PASS_CMD_BUFFERS=1)
endif()
if(APPLE OR wayland)
    set(CMAKE_CXX_VISIBILITY_PRESET hidden)
    set(CMAKE_OBJCXX_VISIBILITY_PRESET hidden)
    set(CMAKE_C_VISIBILITY_PRESET hidden)
    set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)
    set(CMAKE_SKIP_RPATH TRUE)
    add_compile_options(-Wno-nullability-completeness -Wno-unguarded-availability
        $<$<COMPILE_LANGUAGE:OBJCXX>:-fno-objc-arc>)
else()
    include_directories("${prefix}/include")
    add_compile_definitions(ANGLE_ENABLE_D3D11 ANGLE_ENABLE_HLSL ANGLE_IS_WIN
        ANGLE_WINDOWS_NO_FUTEX=1 NOMINMAX WIN32_LEAN_AND_MEAN)
    add_compile_options(-fms-extensions -Wno-ignored-attributes)
endif()
set_source_files_properties("${zlib}/compression_utils_portable.cc" PROPERTIES COMPILE_DEFINITIONS USE_SYSTEM_ZLIB)
add_library(angle_common OBJECT ${common})
add_library(GLESv2 SHARED ${gl} "${zlib}/compression_utils_portable.cc")
target_compile_definitions(GLESv2 PRIVATE LIBANGLE_IMPLEMENTATION LIBGLESV2_IMPLEMENTATION)
add_library(EGL SHARED ${egl})
target_compile_definitions(EGL PRIVATE ANGLE_USE_EGL_LOADER LIBEGL_IMPLEMENTATION
    "ANGLE_DISPATCH_LIBRARY=\"libGLESv2\"")
if(APPLE OR wayland)
    target_compile_definitions(GLESv2 PRIVATE ANGLE_PLATFORM_EXPORT=
        "GL_APICALL=__attribute__((visibility(\"default\")))"
        "GL_API=__attribute__((visibility(\"default\")))")
    target_compile_definitions(EGL PRIVATE "EGLAPI=__attribute__((visibility(\"default\")))")
endif()
if(APPLE)
    foreach(lib GLESv2 EGL)
        target_link_libraries(${lib} PRIVATE angle_common "-framework Metal" "-framework Cocoa"
            "-framework QuartzCore" "-framework IOSurface" "-framework IOKit" "-framework CoreGraphics")
        target_link_options(${lib} PRIVATE LINKER:-dead_strip)
        set_target_properties(${lib} PROPERTIES INSTALL_NAME_DIR "@loader_path" BUILD_WITH_INSTALL_NAME_DIR ON)
    endforeach()
    target_link_libraries(GLESv2 PRIVATE z)
elseif(wayland)
    foreach(lib GLESv2 EGL)
        target_link_libraries(${lib} PRIVATE angle_common dl pthread z)
        target_link_options(${lib} PRIVATE LINKER:-z,defs)
    endforeach()
    target_link_libraries(GLESv2 PRIVATE "${spirv}/source/libSPIRV-Tools.a" wayland-client)
else()
    target_sources(GLESv2 PRIVATE "${src}/src/libGLESv2/libGLESv2_autogen.def")
    target_sources(EGL PRIVATE "${src}/src/libEGL/libEGL_autogen.def")
    target_compile_definitions(EGL PRIVATE EGLAPI=)
    foreach(lib GLESv2 EGL)
        target_link_libraries(${lib} PRIVATE angle_common "${prefix}/lib/libzs.a" dxguid dxgi setupapi gdi32 user32)
    endforeach()
endif()
