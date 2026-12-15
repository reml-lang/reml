function(accessibilitybridge_check_accesskit)
    set(pinned_version 0.23.0)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        set(pinned_version 0.23.2)
    endif()
    get_target_property(header_dir accesskit-static INTERFACE_INCLUDE_DIRECTORIES)
    get_target_property(archive accesskit-static IMPORTED_LOCATION)
    if(NOT EXISTS "${header_dir}/accesskit.h" OR NOT EXISTS "${archive}")
        message(FATAL_ERROR "The AccessKit C ${pinned_version} release has no static package for the selected architecture and toolchain")
    endif()
    file(SHA256 "${header_dir}/accesskit.h" header_hash)
    file(SHA256 "${archive}" archive_hash)
    if(WIN32)
        set(pinned_archives
            a2479f82a7809677b7381bbd869a6df38b1d8c433c9c0464c5c3e550c2e45269
            073a8e825005d982c55b6b66bbc97924dea3d277e3118f5e038811b20c661d92
            d4869cd6abc958def31b8a28418799677b57d0e0dc1a3eb12355a53f18cb9c2a
            123abd8556c67afab2ba137ac85da97f838fe9147b76b1d101bda4a8104ac0ba
            2c8509b18ba6b42551b0897ee125a10ca51affa11ef1cbf262acafe31e714157)
    elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        set(pinned_archives
            8b70231211d2cd6234ab9c3b82698742fa85a8664e559a20772c2d7b0e348e2c
            2314f75ade8bec3fc235b96a6ae6b0defc8bc87bbb73f6fdb7b9f38dadd73689)
    else()
        set(pinned_archives
            ab4a59fbb2fdb19b32191a755a64c87755a742d1850f00445d7f555d6dba0451
            317df846c2de5919acef0b4ca49b44a537ce6810409bea34a0f8aa0a98e38bd2)
    endif()
    if(NOT header_hash STREQUAL "1a99c7a8dac2f5b4fa99ab323d0274ab5a3bbac8bee02220ef941cde4d36af4f"
       OR NOT archive_hash IN_LIST pinned_archives)
        message(FATAL_ERROR "The native adapter requires the official AccessKit C ${pinned_version} header and static archive")
    endif()
endfunction()
