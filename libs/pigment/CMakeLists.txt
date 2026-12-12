project(kritapigment)

ko_compile_for_all_implementations_no_scalar(__per_arch_factory_objs compositeops/KoOptimizedCompositeOpFactoryPerArch.cpp)
ko_compile_for_all_implementations(__per_arch_alpha_applicator_factory_objs KoAlphaMaskApplicatorFactoryImpl.cpp)
ko_compile_for_all_implementations(__per_arch_rgb_scaler_factory_objs KoOptimizedPixelDataScalerU8ToU16FactoryImpl.cpp)

message("Following objects are generated from the per-arch lib")
foreach(_obj IN LISTS __per_arch_factory_objs __per_arch_alpha_applicator_factory_objs __per_arch_rgb_scaler_factory_objs)
    message("    * ${_obj}")
endforeach()

add_subdirectory(tests)
add_subdirectory(benchmarks)

set(kritapigment_SRCS
    DebugPigment.cpp
    KoBasicHistogramProducers.cpp
    KoAlphaMaskApplicatorBase.cpp
    KoOptimizedPixelDataScalerU8ToU16Base.cpp
    KoOptimizedPixelDataScalerU8ToU16Factory.cpp
    KoColor.cpp
    KoColorDisplayRendererInterface.cpp
    KoColorConversionAlphaTransformation.cpp
    KoColorConversionCache.cpp
    KoColorConversions.cpp
    KoColorConversionSystem.cpp
    KoColorConversionTransformation.cpp
    KoColorProofingConversionTransformation.cpp
    KoColorConversionTransformationFactory.cpp
    KoColorModelStandardIds.cpp
    KoColorProfile.cpp
    KoColorSpace.cpp
    KoColorSpaceEngine.cpp
    KoColorSpaceFactory.cpp
    KoColorSpaceMaths.cpp
    KoColorimetryUtils.cpp
    KoColorProfileQuery.h
    KoCmykColorSpaceMaths.cpp
    KoLabColorSpaceMaths.cpp
    KoColorSpaceRegistry.cpp
    KoColorProfileStorage.cpp
    KoColorTransformation.cpp
    KoColorTransformationFactory.cpp
    KoColorTransformationFactoryRegistry.cpp
    KoCompositeColorTransformation.cpp
    KoCompositeOp.cpp
    KoCompositeOpRegistry.cpp
    KoCopyColorConversionTransformation.cpp
    KoFallBackColorTransformation.cpp
    KoHistogramProducer.cpp
    KoGamutMappingUtils.cpp
    KoMultipleColorConversionTransformation.cpp
    colorspaces/KoAlphaColorSpace.cpp
    colorspaces/KoLabColorSpace.cpp
    colorspaces/KoRgbU16ColorSpace.cpp
    colorspaces/KoRgbU8ColorSpace.cpp
    colorspaces/KoSimpleColorSpaceEngine.cpp
    compositeops/KoOptimizedCompositeOpFactory.cpp
    compositeops/KoOptimizedCompositeOpFactoryPerArch_Scalar.cpp
    compositeops/KoAlphaDarkenParamsWrapper.cpp
    compositeops/KoColorSpaceBlendingPolicy.cpp
    ${__per_arch_factory_objs}
    ${__per_arch_alpha_applicator_factory_objs}
    ${__per_arch_rgb_scaler_factory_objs}
    KoAlphaMaskApplicatorFactory.cpp
    colorprofiles/KoDummyColorProfile.cpp
    resources/KoAbstractGradient.cpp
    resources/KoColorSet.cpp
    resources/KisSwatch.cpp
    resources/KisSwatchGroup.cpp
    resources/KoPattern.cpp
    resources/KoStopGradient.cpp
    resources/KoSegmentGradient.cpp
    resources/KoCachedGradient.h
    resources/KisGradientConversion.cpp
    resources/KisUniqueColorSet.cpp
)

if(MSVC OR (WIN32 AND "${CMAKE_CXX_COMPILER_ID}" STREQUAL "Intel"))
  # avoid "cannot open file 'LIBC.lib'" error
  set(CMAKE_SHARED_LINKER_FLAGS "${CMAKE_SHARED_LINKER_FLAGS} /NODEFAULTLIB:LIBC.LIB")
endif()

kis_add_library(kritapigment SHARED ${kritapigment_SRCS})

target_sources(kritapigment
  PRIVATE
    KoColorProfileQuery.h
)

generate_export_header(kritapigment)

target_include_directories( kritapigment
    PUBLIC
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/resources>
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/compositeops>
)

target_link_libraries( kritapigment
    PUBLIC
        kritastore
        kritaglobal
        kritaresources
        kritacommand
        ${LINK_OPENEXR_LIB}
        kritamultiarch
        KF${KF_MAJOR}::I18n 
        KF${KF_MAJOR}::ConfigCore
        Qt${QT_MAJOR_VERSION}::Core
        Qt${QT_MAJOR_VERSION}::Gui
        Qt${QT_MAJOR_VERSION}::Xml
        Boost::boost
    PRIVATE
        kritaplugin
)

set_target_properties(kritapigment PROPERTIES
    VERSION ${GENERIC_KRITA_LIB_VERSION} SOVERSION ${GENERIC_KRITA_LIB_SOVERSION}
)

# Krita-Rewrite: optional Rust kernels (OFF by default; pure C++ fallback if
# cargo is missing). See rust-kernels/README.md and KRITA_REWRITE_LOWEND.md.
option(KRITA_RUST_KERNELS "Build pigment kernels from Rust (requires cargo)" OFF)
if(KRITA_RUST_KERNELS)
    find_program(KRITA_CARGO cargo)
    if(NOT KRITA_CARGO)
        message(WARNING "KRITA_RUST_KERNELS=ON but cargo not found; falling back to C++ kernels")
        set(KRITA_RUST_KERNELS OFF)
    endif()
endif()
if(KRITA_RUST_KERNELS)
    set(KRITA_RUST_SRC_DIR ${CMAKE_CURRENT_SOURCE_DIR}/rust-kernels)
    if(WIN32)
        set(KRITA_RUST_TARGET x86_64-pc-windows-gnu)
        set(KRITA_RUST_TARGET_ARG --target ${KRITA_RUST_TARGET})
        set(KRITA_RUST_LIB_DIR ${KRITA_RUST_SRC_DIR}/target/${KRITA_RUST_TARGET}/release)
    else()
        set(KRITA_RUST_TARGET_ARG "")
        set(KRITA_RUST_LIB_DIR ${KRITA_RUST_SRC_DIR}/target/release)
    endif()
    # Declared output name is ours; copy-staticlib.cmake copies whichever
    # filename cargo emitted (lib*.a on GNU targets, *.lib on MSVC).
    set(KRITA_RUST_LIB ${KRITA_RUST_LIB_DIR}/krita_pigment_kernels.a)
    add_custom_command(
        OUTPUT ${KRITA_RUST_LIB}
        COMMAND ${KRITA_CARGO} build --release ${KRITA_RUST_TARGET_ARG} --manifest-path ${KRITA_RUST_SRC_DIR}/Cargo.toml
        COMMAND ${CMAKE_COMMAND} -DSRC_DIR=${KRITA_RUST_LIB_DIR} -DDST=${KRITA_RUST_LIB} -P ${KRITA_RUST_SRC_DIR}/copy-staticlib.cmake
        DEPENDS ${KRITA_RUST_SRC_DIR}/src/lib.rs ${KRITA_RUST_SRC_DIR}/Cargo.toml ${KRITA_RUST_SRC_DIR}/copy-staticlib.cmake
        COMMENT "Building krita-pigment-kernels (Rust)"
        VERBATIM)
    add_custom_target(krita_pigment_kernels_build DEPENDS ${KRITA_RUST_LIB})
    add_library(krita_pigment_kernels STATIC IMPORTED GLOBAL)
    set_target_properties(krita_pigment_kernels PROPERTIES IMPORTED_LOCATION ${KRITA_RUST_LIB})
    add_dependencies(krita_pigment_kernels krita_pigment_kernels_build)
    if(WIN32)
        set_property(TARGET krita_pigment_kernels PROPERTY INTERFACE_LINK_LIBRARIES "ws2_32;bcrypt")
    endif()
    target_compile_definitions(kritapigment PRIVATE KRITA_HAVE_RUST_KERNELS=1)
    target_link_libraries(kritapigment PRIVATE krita_pigment_kernels)
endif()

install(TARGETS kritapigment  ${INSTALL_TARGETS_DEFAULT_ARGS})
