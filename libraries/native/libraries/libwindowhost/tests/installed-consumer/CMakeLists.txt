cmake_minimum_required(VERSION 3.24)
project(windowhost_consumer LANGUAGES C)

find_package(windowhost CONFIG REQUIRED)

add_executable(consumer main.c)
target_compile_features(consumer PRIVATE c_std_17)
target_link_libraries(consumer PRIVATE windowhost::windowhost)

enable_testing()
add_test(NAME installed_consumer COMMAND consumer)
