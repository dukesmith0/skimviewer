cmake_minimum_required(VERSION 3.25)
project(kernel CXX)

set(PRODUCT_CLI "skimview" CACHE STRING "Product command name, used for the executable")
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(OpenCASCADE 8.0.2 EXACT CONFIG REQUIRED)
find_package(mimalloc 3.7.3 CONFIG REQUIRED)

add_executable(kernel src/main.cpp src/reader.cpp src/process.cpp src/send.cpp src/exact.cpp app.manifest)
set_target_properties(kernel PROPERTIES OUTPUT_NAME ${PRODUCT_CLI}-kernel)
target_include_directories(kernel SYSTEM PRIVATE ${OpenCASCADE_INCLUDE_DIR})
target_compile_options(kernel PRIVATE /W4 /WX /utf-8 /external:W0)
target_compile_definitions(kernel PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN _USE_MATH_DEFINES)
target_link_options(kernel PRIVATE /include:mi_version
  /Brepro) # no time of the build in it: its bytes are part of the key of the cache, so the same sources have to give the same bytes
target_link_libraries(kernel PRIVATE mimalloc # first, so that it takes over malloc before OCCT's DLLs load
  TKernel TKMath TKG2d TKG3d TKGeomBase TKBRep TKGeomAlgo TKTopAlgo TKShHealing TKBO TKMesh TKDE TKXSBase TKDESTEP)
