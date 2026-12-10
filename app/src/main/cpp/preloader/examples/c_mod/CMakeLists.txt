cmake_minimum_required(VERSION 3.22)
project(example_c_mod LANGUAGES C)

set(CMAKE_C_STANDARD 11)
add_library(example_c_mod SHARED src/mod_main.c)
target_include_directories(example_c_mod PRIVATE ../../include)
target_link_options(example_c_mod PRIVATE -Wl,--allow-shlib-undefined)
