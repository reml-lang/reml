cmake_minimum_required(VERSION 3.24)
project(windowhost_native_consumer LANGUAGES C)

find_package(windowhost CONFIG REQUIRED)

add_executable(native_consumer main.c)
target_compile_features(native_consumer PRIVATE c_std_17)
target_link_libraries(native_consumer PRIVATE windowhost::windowhost libcocoa::libcocoa)

enable_testing()
add_test(NAME installed_native_consumer COMMAND native_consumer)
