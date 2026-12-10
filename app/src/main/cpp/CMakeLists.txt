cmake_minimum_required(VERSION 3.22)
project(levi LANGUAGES CXX)

set(CMAKE_BUILD_TYPE RelWithDebInfo CACHE STRING "Build type" FORCE)
set(BUILD_SHARED_LIBS ON CACHE BOOL "Build shared libraries" FORCE)

if(ANDROID)
    set(CMAKE_POSITION_INDEPENDENT_CODE ON)
    add_link_options("-Wl,-z,max-page-size=16384")
endif()

# preloader is now built in pure Rust (app/src/main/cpp/preloader) via cargo-ndk
# into app/src/main/jniLibs/arm64-v8a/libpreloader.so
add_subdirectory(libHttpClient/Build/libHttpClient.Android)
add_subdirectory(worldtools)
