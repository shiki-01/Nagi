cmake_minimum_required(VERSION 3.16)
project(fcitx5-nagi VERSION 0.1.0 LANGUAGES CXX)

# Fcitx5 のヘッダは C++20 を要求する版がある。コード自体は C++17 で書いてあるので、
# 古い Fcitx5 向けには -DCMAKE_CXX_STANDARD=17 で上書きできる
if(NOT CMAKE_CXX_STANDARD)
  set(CMAKE_CXX_STANDARD 20)
endif()
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)

option(NAGI_BUILD_TESTS "Build unit tests (JSON helper)" ON)

find_package(Fcitx5Core REQUIRED)

# アドオン本体（nagi.so）。Fcitx5 は addon 定義の Library= から `<name>.so` を読み込む
add_library(nagi MODULE src/nagi.cpp src/bridge.cpp)
target_link_libraries(nagi PRIVATE Fcitx5::Core)
target_compile_options(nagi PRIVATE -Wall -Wextra)
set_target_properties(nagi PROPERTIES PREFIX "")

install(TARGETS nagi DESTINATION "${FCITX_INSTALL_ADDONDIR}")
install(FILES data/nagi-addon.conf
        DESTINATION "${FCITX_INSTALL_PKGDATADIR}/addon" RENAME nagi.conf)
install(FILES data/nagi.conf
        DESTINATION "${FCITX_INSTALL_PKGDATADIR}/inputmethod" RENAME nagi.conf)

if(NAGI_BUILD_TESTS)
  enable_testing()
  add_executable(nagi_json_test test/json_test.cpp)
  target_compile_options(nagi_json_test PRIVATE -Wall -Wextra)
  add_test(NAME json COMMAND nagi_json_test)

  # 応答と同じ読み取りで届いた通知が request() の後も取り出せること（Fcitx5 不要）
  add_executable(nagi_bridge_test test/bridge_test.cpp src/bridge.cpp)
  target_compile_options(nagi_bridge_test PRIVATE -Wall -Wextra)
  add_test(NAME bridge COMMAND nagi_bridge_test)
endif()
