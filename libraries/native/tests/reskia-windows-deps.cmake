# 固定した Reskia の5件を同一の Windows ツールチェーンで構築する。
cmake_minimum_required(VERSION 3.26.4)
if(NOT IS_ABSOLUTE "${root}" OR NOT IS_ABSOLUTE "${out}" OR EXISTS "${out}")
    message(FATAL_ERROR "root に Reskia、out に未使用の絶対パスを指定してください")
endif()
if(NOT CMAKE_HOST_WIN32 AND NOT EXISTS "$ENV{CMAKE_TOOLCHAIN_FILE}")
    message(FATAL_ERROR "クロスビルドでは CMAKE_TOOLCHAIN_FILE が必要です")
endif()
if(NOT DEFINED jobs)
    set(jobs 4)
endif()
set(prefix "${out}/prefix")
function(reml_dependency name)
    set(src "${root}/third_party/src/${name}")
    if(name STREQUAL "expat")
        string(APPEND src "/expat")
    endif()
    set(dir "${out}/dep-${name}")
    execute_process(COMMAND "${CMAKE_COMMAND}" -S "${src}" -B "${dir}" -G Ninja
        -DCMAKE_BUILD_TYPE=Release "-DCMAKE_INSTALL_PREFIX=${prefix}"
        "-DCMAKE_PREFIX_PATH=${prefix}" -DCMAKE_INSTALL_LIBDIR=lib
        -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DBUILD_SHARED_LIBS=OFF ${ARGN}
        COMMAND_ERROR_IS_FATAL ANY)
    file(GLOB configs "${dir}/CMakeFiles/*/CMakeSystem.cmake")
    list(GET configs 0 config)
    file(STRINGS "${config}" system REGEX "^set[(]CMAKE_SYSTEM_NAME \"Windows\"[)]")
    if(NOT system)
        message(FATAL_ERROR "${name} の対象 OS が Windows ではありません")
    endif()
    execute_process(COMMAND "${CMAKE_COMMAND}" --build "${dir}" --target install
        --parallel "${jobs}" COMMAND_ERROR_IS_FATAL ANY)
endfunction()

reml_dependency(zlib -DZLIB_BUILD_SHARED=OFF -DZLIB_BUILD_TESTING=OFF)
reml_dependency(libpng -DPNG_SHARED=OFF -DPNG_TESTS=OFF -DPNG_TOOLS=OFF
    "-DZLIB_ROOT=${prefix}" -DZLIB_USE_STATIC_LIBS=ON)
reml_dependency(libjpeg-turbo -DENABLE_SHARED=OFF -DENABLE_STATIC=ON -DWITH_TURBOJPEG=OFF
    -DWITH_JPEG8=ON -DWITH_SIMD=OFF -DWITH_TOOLS=OFF -DWITH_TESTS=OFF)
reml_dependency(expat -DEXPAT_SHARED_LIBS=OFF -DEXPAT_BUILD_DOCS=OFF -DEXPAT_BUILD_EXAMPLES=OFF
    -DEXPAT_BUILD_TESTS=OFF -DEXPAT_BUILD_TOOLS=OFF)
reml_dependency(libwebp -DWEBP_BUILD_ANIM_UTILS=OFF -DWEBP_BUILD_CWEBP=OFF
    -DWEBP_BUILD_DWEBP=OFF -DWEBP_BUILD_GIF2WEBP=OFF -DWEBP_BUILD_IMG2WEBP=OFF
    -DWEBP_BUILD_VWEBP=OFF -DWEBP_BUILD_WEBPINFO=OFF -DWEBP_BUILD_WEBPMUX=OFF
    -DWEBP_BUILD_EXTRAS=OFF -DWEBP_BUILD_LIBWEBPMUX=ON)
file(GLOB archives RELATIVE "${prefix}" "${prefix}/lib/*.lib" "${prefix}/lib/*.a")
if(NOT archives)
    message(FATAL_ERROR "静的ライブラリが見つかりません")
endif()
foreach(archive IN LISTS archives)
    file(SHA256 "${prefix}/${archive}" hash)
    file(APPEND "${out}/SHA256SUMS" "${hash}  ${archive}\n")
endforeach()
message(STATUS "RESKIA_THIRD_PARTY_PREFIX=${prefix}")
