# Builds the app with its extensions, and the tests. Use scripts/build.sh, which
# also builds Open CASCADE and packs the result.
cmake_minimum_required(VERSION 3.20)

set(CMAKE_OSX_DEPLOYMENT_TARGET 10.15 CACHE STRING "")
set(CMAKE_OSX_ARCHITECTURES "arm64;x86_64" CACHE STRING "")
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release CACHE STRING "" FORCE)
endif()
project(CADQuickLook VERSION 1.0.2 LANGUAGES C CXX OBJCXX)

option(CQL_DIAGNOSTICS "The preview extension logs what it shows. Only for tests." OFF)
option(CQL_SELF_TEST "With CQL_DIAGNOSTICS: it also moves the model by itself." OFF)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_OBJCXX_STANDARD 17)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_OBJCXX_VISIBILITY_PRESET hidden)
set(CMAKE_BUILD_RPATH_USE_ORIGIN OFF)
# No path of the build machine may end up in the binaries.
# New SDKs warn that their libc++ is meant for macOS 11 and later. What is used
# of it here (streams, strings, locales, mutexes, shared_ptr) exists in 10.15.
add_compile_options("SHELL:-Wno-\\#warnings")
add_link_options(LINKER:-no_warn_duplicate_libraries)
add_compile_options("-ffile-prefix-map=${CMAKE_SOURCE_DIR}/=" -Wall -Wextra -Wno-unused-parameter "$<$<COMPILE_LANGUAGE:OBJCXX>:-fobjc-arc>")

# The process that reads STEP, IGES and BREP files. The app and the extensions
# contain it as an XPC service; tests run it directly. The library is shared by
# all of them, and it is the place to exchange Open CASCADE, as its license wants it.
find_package(OpenCASCADE REQUIRED CONFIG)
add_library(reader SHARED reader/reader.cpp)
set_target_properties(reader PROPERTIES OUTPUT_NAME CADReader INSTALL_NAME_DIR "@rpath" BUILD_WITH_INSTALL_NAME_DIR ON)
target_include_directories(reader SYSTEM PRIVATE ${OpenCASCADE_INCLUDE_DIR})
target_link_libraries(reader PRIVATE TKDESTEP TKDEIGES TKXCAF TKMesh)
target_link_options(reader PRIVATE LINKER:-dead_strip)
add_executable(cad-reader reader/start.c)
target_link_libraries(cad-reader PRIVATE reader)

# The Rust core, one library per architecture, then joined.
find_program(CARGO cargo REQUIRED)
file(GLOB rust_sources CONFIGURE_DEPENDS core/src/*.rs)
set(slices)
foreach(arch ${CMAKE_OSX_ARCHITECTURES})
  string(REPLACE arm64 aarch64 rust_arch ${arch})
  set(minimum ${CMAKE_OSX_DEPLOYMENT_TARGET})
  if(arch STREQUAL arm64)
    set(minimum 11.0)
  endif()
  set(slice ${CMAKE_BINARY_DIR}/cargo/${rust_arch}-apple-darwin/release/libcad_core.a)
  list(APPEND slices ${slice})
  add_custom_command(
    OUTPUT ${slice}
    COMMAND ${CMAKE_COMMAND} -E env MACOSX_DEPLOYMENT_TARGET=${minimum} CARGO=${CARGO}
            ${CMAKE_SOURCE_DIR}/scripts/build-core.sh ${rust_arch}-apple-darwin ${CMAKE_BINARY_DIR}/cargo
    DEPENDS ${rust_sources} core/Cargo.toml core/Cargo.lock scripts/build-core.sh
    VERBATIM)
endforeach()
set(core_library ${CMAKE_BINARY_DIR}/libcad_core.a)
add_custom_command(OUTPUT ${core_library} COMMAND lipo -create ${slices} -output ${core_library} DEPENDS ${slices} VERBATIM)
add_custom_target(core_build DEPENDS ${core_library})
# The app and both extensions share this library.
file(WRITE ${CMAKE_BINARY_DIR}/empty.c "")
set(exports ${CMAKE_SOURCE_DIR}/core/include/cad_core.exports)
add_library(core SHARED ${CMAKE_BINARY_DIR}/empty.c)
add_dependencies(core core_build)
set_target_properties(core PROPERTIES OUTPUT_NAME CADCore LINKER_LANGUAGE CXX INSTALL_NAME_DIR "@rpath" BUILD_WITH_INSTALL_NAME_DIR ON
                      LINK_DEPENDS "${exports};${core_library}")
target_include_directories(core PUBLIC core/include)
target_link_libraries(core PRIVATE ${core_library})
target_link_options(core PRIVATE "LINKER:-exported_symbols_list,${exports}" LINKER:-dead_strip)

add_library(shared STATIC mac/shared/CQLModelLoader.mm mac/shared/CQLReaderService.mm mac/shared/CQLScene.mm mac/shared/CQLViewerView.mm)
target_include_directories(shared PUBLIC mac/shared)
target_link_libraries(shared PUBLIC core "-framework Cocoa" "-framework SceneKit")
target_compile_options(shared PRIVATE -fapplication-extension)
if(CQL_DIAGNOSTICS)
  target_compile_definitions(shared PRIVATE CQL_DIAGNOSTICS $<$<BOOL:${CQL_SELF_TEST}>:CQL_SELF_TEST>)
endif()

# Bundles
find_package(Python3 REQUIRED COMPONENTS Interpreter)
execute_process(COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/make-plists.py ${PROJECT_VERSION} ${CMAKE_BINARY_DIR}
                COMMAND_ERROR_IS_FATAL ANY)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS scripts/make-plists.py)

function(add_extension name source)
  add_executable(${name} MACOSX_BUNDLE ${source})
  set_target_properties(${name} PROPERTIES BUNDLE_EXTENSION appex BUILD_RPATH "@executable_path/../../../../Frameworks" MACOSX_BUNDLE_INFO_PLIST ${CMAKE_BINARY_DIR}/${name}-Info.plist)
  target_compile_options(${name} PRIVATE -fapplication-extension)
  target_link_options(${name} PRIVATE -fapplication-extension "LINKER:-e,_NSExtensionMain" LINKER:-dead_strip)
  target_link_libraries(${name} PRIVATE shared ${ARGN})
endfunction()
add_extension(Preview mac/preview/PreviewViewController.mm "-framework Quartz")
add_extension(Thumbnail mac/thumbnail/ThumbnailProvider.mm "-framework QuickLookThumbnailing")

function(add_reader_service name rpath)
  add_executable(${name}Reader MACOSX_BUNDLE reader/start.c)
  set_target_properties(${name}Reader PROPERTIES OUTPUT_NAME Reader BUNDLE_EXTENSION xpc RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/services/${name}
                        BUILD_RPATH "@executable_path/${rpath}" MACOSX_BUNDLE_INFO_PLIST ${CMAKE_BINARY_DIR}/${name}Reader-Info.plist)
  target_link_libraries(${name}Reader PRIVATE reader)
endfunction()
add_reader_service(App ../../../../Frameworks)
add_reader_service(Preview ../../../../../../../Frameworks)
add_reader_service(Thumbnail ../../../../../../../Frameworks)

set(icon packaging/icon/AppIcon.icns)
set_source_files_properties(${icon} PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
add_executable(CADQuickLook MACOSX_BUNDLE mac/app/main.mm ${icon})
set_target_properties(CADQuickLook PROPERTIES OUTPUT_NAME CADQuickLook BUILD_RPATH "@executable_path/../Frameworks" MACOSX_BUNDLE_INFO_PLIST ${CMAKE_BINARY_DIR}/App-Info.plist)
target_link_libraries(CADQuickLook PRIVATE shared)
target_link_options(CADQuickLook PRIVATE LINKER:-dead_strip)

# Tests and tools
enable_testing()
add_executable(make-samples tests/make_samples.cpp)
target_include_directories(make-samples SYSTEM PRIVATE ${OpenCASCADE_INCLUDE_DIR})
target_link_libraries(make-samples PRIVATE core TKBO TKPrim TKDESTEP TKDEIGES TKXCAF z)
add_executable(brep-test tests/brep_test.cpp)
target_link_libraries(brep-test PRIVATE core)
add_executable(viewer-test tests/viewer_test.mm)
target_link_libraries(viewer-test PRIVATE shared)
add_executable(preview-test tests/preview_test.mm mac/preview/PreviewViewController.mm)
target_link_libraries(preview-test PRIVATE shared "-framework Quartz")
add_executable(quicklook-host tests/quicklook_host.mm)
target_link_libraries(quicklook-host PRIVATE "-framework Cocoa" "-framework Quartz")
target_compile_options(quicklook-host PRIVATE -Wno-deprecated-declarations)

set(samples ${CMAKE_BINARY_DIR}/samples)
add_test(NAME samples COMMAND make-samples ${samples})
set_tests_properties(samples PROPERTIES FIXTURES_SETUP samples)
foreach(suite valid hostile stuck)
  add_test(NAME brep-${suite} COMMAND brep-test ${suite} ${samples})
  set_tests_properties(brep-${suite} PROPERTIES FIXTURES_REQUIRED samples TIMEOUT 300)
endforeach()
add_test(NAME scripts COMMAND ${CMAKE_SOURCE_DIR}/tests/scripts_test.sh ${CMAKE_BINARY_DIR})
set_tests_properties(scripts PROPERTIES TIMEOUT 120)
add_test(NAME viewer COMMAND viewer-test ${samples})
set_tests_properties(viewer PROPERTIES FIXTURES_REQUIRED samples TIMEOUT 120)
add_test(NAME preview COMMAND preview-test ${samples})
set_tests_properties(preview PROPERTIES FIXTURES_REQUIRED samples TIMEOUT 120)
