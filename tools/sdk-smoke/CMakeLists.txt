cmake_minimum_required(VERSION 3.25)

project(sdk-smoke LANGUAGES CXX)

if (NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    # The SDK libraries are exported with Release configuration.
    set(CMAKE_BUILD_TYPE Release CACHE STRING "Build type" FORCE)
endif()

if (NOT DEFINED SOLENE_ENGINE_SDK OR SOLENE_ENGINE_SDK STREQUAL "")
    if (DEFINED ENV{SOLENE_ENGINE_SDK} AND NOT "$ENV{SOLENE_ENGINE_SDK}" STREQUAL "")
        set(SOLENE_ENGINE_SDK "$ENV{SOLENE_ENGINE_SDK}")
    else()
        message(FATAL_ERROR
            "Set -DSOLENE_ENGINE_SDK=<sdk path> or the SOLENE_ENGINE_SDK environment variable "
            "to the fetched SDK directory (for example ~/.cache/solene/engine/<key>).")
    endif()
endif()
get_filename_component(SOLENE_ENGINE_SDK "${SOLENE_ENGINE_SDK}" ABSOLUTE)

if (NOT EXISTS "${SOLENE_ENGINE_SDK}/engine-flags.cmake")
    message(FATAL_ERROR "Not a Solene engine SDK (missing engine-flags.cmake): ${SOLENE_ENGINE_SDK}")
endif()
if (NOT EXISTS "${SOLENE_ENGINE_SDK}/share/Lagom/LagomConfig.cmake")
    message(FATAL_ERROR "Not a Solene engine SDK (missing share/Lagom/LagomConfig.cmake): ${SOLENE_ENGINE_SDK}")
endif()

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# The SDK ships the compile definitions its LibWebView was built with. A mismatch changes class layouts.
include("${SOLENE_ENGINE_SDK}/engine-flags.cmake")

# When the engine was built with Vulkan, the exported Lagom::Gfx target exposes Vulkan::Headers.
# The SDK's LagomConfig.cmake does not call find_dependency() for it, so provide the target from the host toolchain.
if (NOT TARGET Vulkan::Headers)
    find_package(Vulkan QUIET)
endif()
find_package(OpenSSL REQUIRED)

# The cache would keep the headers of the previous engine after an update.
unset(Lagom_DIR CACHE)
find_package(Lagom CONFIG REQUIRED PATHS "${SOLENE_ENGINE_SDK}/share/Lagom" NO_DEFAULT_PATH)

add_executable(sdk-smoke main.cpp)

target_compile_features(sdk-smoke PRIVATE cxx_std_23)
target_compile_definitions(sdk-smoke PRIVATE "SOLENE_ENGINE_SDK_DIR=\"${SOLENE_ENGINE_SDK}\"")
if (CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(sdk-smoke PRIVATE -fno-exceptions)
endif()

target_link_libraries(sdk-smoke PRIVATE
    Lagom::AK
    Lagom::Core
    Lagom::FileSystem
    Lagom::Gfx
    Lagom::IPC
    Lagom::Main
    Lagom::URL
    Lagom::WebView
)

# The binary lives outside the SDK, so point its runtime search path at the SDK shared libraries.
set_target_properties(sdk-smoke PROPERTIES
    BUILD_RPATH "${SOLENE_ENGINE_SDK}/lib"
    INSTALL_RPATH "${SOLENE_ENGINE_SDK}/lib"
)
