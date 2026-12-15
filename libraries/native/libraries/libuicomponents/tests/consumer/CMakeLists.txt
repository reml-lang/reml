cmake_minimum_required(VERSION 3.20)
project(uicomponents_consumer LANGUAGES C CXX)

find_package(uicomponents CONFIG REQUIRED)
enable_testing()

add_executable(consumer_c main.c)
target_link_libraries(consumer_c PRIVATE uicomponents::widgets)
add_test(NAME consumer.c COMMAND consumer_c)

add_executable(consumer_cxx main.cpp)
target_link_libraries(consumer_cxx PRIVATE uicomponents::widgets uicomponents::core)
add_test(NAME consumer.cxx COMMAND consumer_cxx)

add_executable(consumer_classic classic.cpp)
target_compile_features(consumer_classic PRIVATE cxx_std_11)
target_link_libraries(consumer_classic PRIVATE uicomponents::classic)
add_test(NAME consumer.classic COMMAND consumer_classic)
