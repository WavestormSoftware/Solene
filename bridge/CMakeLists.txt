cmake_minimum_required(VERSION 3.25)

project(solene-bridge LANGUAGES CXX)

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
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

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

add_library(solene_bridge SHARED
    src/api.cpp
    src/protocol.cpp
    src/engine.cpp
    src/helper_processes.cpp
    src/view.cpp
    src/view_commands.cpp
    src/load_failure.cpp
    src/input.cpp
    src/frames.cpp
    src/basics.cpp
    src/prompts.cpp
    src/find_zoom_context.cpp
    src/page_features.cpp
    src/pictures.cpp
    src/pickers.cpp
    src/media.cpp
    src/location.cpp
    src/video_windows.cpp
    src/notifications.cpp
    src/content_blocking.cpp
    src/logins.cpp
    src/fetch.cpp
    src/preferences.cpp
    src/site_data.cpp
    src/processes.cpp
    src/downloads.cpp
    src/permissions_auth_files.cpp
    src/history.cpp
    src/autocomplete.cpp
    src/extensions.cpp
    src/extension_state.cpp
    src/extension_views.cpp
    src/extension_windows.cpp
)
if (WIN32)
    target_sources(solene_bridge PRIVATE solene_bridge.def)
endif()

target_compile_features(solene_bridge PRIVATE cxx_std_23)
# Where the engine is when the host doesn't say. Not in the cache, which would keep the folder of an older engine.
if (NOT DEFINED SOLENE_BRIDGE_DEFAULT_SDK_DIR)
    set(SOLENE_BRIDGE_DEFAULT_SDK_DIR "${SOLENE_ENGINE_SDK}")
endif()
target_compile_definitions(solene_bridge PRIVATE "SOLENE_BRIDGE_DEFAULT_SDK_DIR=\"${SOLENE_BRIDGE_DEFAULT_SDK_DIR}\"")
target_include_directories(solene_bridge
    PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/include"
    PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/src"
)
if (MSVC)
    # The flags Ladybird uses for its own code (Meta/CMake/compile_options.cmake).
    target_compile_options(solene_bridge PRIVATE /W4 /EHs- /Zc:dllexportInlines- /guard:cf -Wno-microsoft-unqualified-friend)
    target_link_options(solene_bridge PRIVATE /GUARD:CF)
elseif (CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(solene_bridge PRIVATE -fno-exceptions -Wall -Wextra)
endif()
if (CMAKE_CXX_COMPILER_ID MATCHES "Clang")
    target_compile_options(solene_bridge PRIVATE -Wno-unqualified-std-cast-call)
endif()

target_link_libraries(solene_bridge PRIVATE
    Lagom::AK
    Lagom::Core
    Lagom::Database
    Lagom::FileSystem
    Lagom::Gfx
    Lagom::HTTP
    Lagom::IPC
    Lagom::Requests
    Lagom::Threading
    Lagom::URL
    Lagom::WebView
)

# During development the bridge lives outside the SDK. An installed one lies next to the engine's libraries.
if (NOT DEFINED SOLENE_BRIDGE_RPATH)
    set(SOLENE_BRIDGE_RPATH "${SOLENE_ENGINE_SDK}/lib")
endif()
set_target_properties(solene_bridge PROPERTIES BUILD_WITH_INSTALL_RPATH ON INSTALL_RPATH "${SOLENE_BRIDGE_RPATH}")

option(SOLENE_BRIDGE_BUILD_TESTS "Build the headless bridge smoke test" ON)

if (SOLENE_BRIDGE_BUILD_TESTS)
    get_filename_component(SOLENE_BRIDGE_PNG_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/bridge-smoke" ABSOLUTE)

    function(solene_bridge_test name)
        add_executable(${name} ${ARGN} src/protocol.cpp)
        target_compile_features(${name} PRIVATE cxx_std_23)
        target_compile_definitions(${name} PRIVATE
            "SOLENE_BRIDGE_PNG_DIR=\"${SOLENE_BRIDGE_PNG_DIR}\""
            "SOLENE_ENGINE_SDK_DIR=\"${SOLENE_ENGINE_SDK}\""
        )
        target_include_directories(${name} PRIVATE
            "${CMAKE_CURRENT_SOURCE_DIR}/include"
            "${CMAKE_CURRENT_SOURCE_DIR}/src"
        )
        if (CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
            target_compile_options(${name} PRIVATE -Wall -Wextra)
        endif()
        if (CMAKE_CXX_COMPILER_ID MATCHES "Clang")
            target_compile_options(${name} PRIVATE -Wno-missing-designated-field-initializers)
        endif()
        target_link_libraries(${name} PRIVATE
            solene_bridge
            Lagom::AK
            Lagom::Core
            Lagom::Gfx
            Lagom::URL
        )
        set_target_properties(${name} PROPERTIES
            BUILD_RPATH "${SOLENE_ENGINE_SDK}/lib;${CMAKE_BINARY_DIR}"
            INSTALL_RPATH "${SOLENE_ENGINE_SDK}/lib;${CMAKE_BINARY_DIR}"
        )
    endfunction()

    solene_bridge_test(bridge-smoke test/bridge_smoke.cpp)
    solene_bridge_test(bridge-features test/feature_smoke.cpp test/feature_patched.cpp test/feature_extensions.cpp)
endif()
