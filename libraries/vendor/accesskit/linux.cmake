# Linux の統合ランタイムは Rust の共有版だけを使う。
function(reml_check_linux_accesskit sdk arch)
    file(SHA256 "${sdk}/include/accesskit.h" header)
    if(NOT header STREQUAL "1a99c7a8dac2f5b4fa99ab323d0274ab5a3bbac8bee02220ef941cde4d36af4f")
        message(FATAL_ERROR "AccessKit C のヘッダーが一致しません")
    endif()
    if(arch STREQUAL "aarch64")
        set(dir "${sdk}/lib/linux/aarch64/shared")
        file(SHA256 "${sdk}/Cargo.lock" lock)
        file(SHA256 "${dir}/libaccesskit.so" binary)
        file(READ "${dir}/build.sha256" record)
        if(NOT lock STREQUAL "e1b09ccedaca800c7a3e418005b012e38b0f31a071a80c021e32137965b68500" OR
           NOT record STREQUAL "c1e48a7cef12bba675ef364590ddb1fda7b4319155f1e3633a1c626bef420836\n${binary}\n")
            message(FATAL_ERROR "AccessKit C のローカルビルド記録が一致しません")
        endif()
    elseif(arch STREQUAL "x86_64")
        file(SHA256 "${sdk}/lib/linux/x86_64/shared/libaccesskit.so" binary)
        if(NOT binary STREQUAL "65d0fb7535c43f9b614730f7e111f165d851ad489fc4d83b1fe6fda8b2ac88a6")
            message(FATAL_ERROR "AccessKit C 0.23.2 公式共有版が一致しません")
        endif()
    else()
        message(FATAL_ERROR "Linux の AccessKit C は GNU arm64 と x86_64 が対象です")
    endif()
endfunction()

if(CMAKE_SCRIPT_MODE_FILE)
    reml_check_linux_accesskit("${sdk}" "${arch}")
endif()

function(reml_linux_accesskit sdk)
    reml_check_linux_accesskit("${sdk}" "${CMAKE_SYSTEM_PROCESSOR}")
    # 単体試験は公式静的版の照合を維持する。こちらでは同じ C ソースを共有版に接続する。
    add_library(accessibilitybridge_linux STATIC
        libraries/libaccessibilitybridge/src/linux.c
        libraries/libaccessibilitybridge/src/accesskit_tree.c)
    target_link_libraries(accessibilitybridge_linux PRIVATE accessibilitybridge)
    target_include_directories(accessibilitybridge_linux PRIVATE "${sdk}/include")
endfunction()
