# sentinal-engine: asks Sentinal's own small model one kind of question.
# Build it with scripts/build-model-engine.sh, which fetches the pinned llama.cpp.
cmake_minimum_required(VERSION 3.22)
project(sentinal-engine CXX C)

set(LLAMA_SOURCE "" CACHE PATH "The unpacked, checked llama.cpp source")
if(NOT EXISTS "${LLAMA_SOURCE}/include/llama.h")
  message(FATAL_ERROR "LLAMA_SOURCE is not a llama.cpp source folder")
endif()

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
# Only what the models need: no server, tools, web page, network or downloads.
# llama.cpp leaves those out by itself when it is not the top project.
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(LLAMA_BUILD_COMMON OFF CACHE BOOL "" FORCE)
set(LLAMA_OPENSSL OFF CACHE BOOL "" FORCE)
set(GGML_OPENMP OFF CACHE BOOL "" FORCE)
# Nothing chosen from the computer it is built on.
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
# No folder names of the building computer inside the program.
add_compile_options("-ffile-prefix-map=${LLAMA_SOURCE}=llama.cpp" "-ffile-prefix-map=${CMAKE_SOURCE_DIR}=engine")
add_subdirectory("${LLAMA_SOURCE}" llama EXCLUDE_FROM_ALL)

add_executable(sentinal-engine engine.cpp)
target_link_libraries(sentinal-engine PRIVATE llama)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # One file that runs on any distribution. musl gives threads a small stack;
  # llama.cpp expects the usual 8 MB.
  target_link_options(sentinal-engine PRIVATE -static -s -Wl,-z,stack-size=8388608)
endif()
target_compile_options(sentinal-engine PRIVATE -Wall -Wextra)
