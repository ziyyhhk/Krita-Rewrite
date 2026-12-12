# Copy the Rust staticlib cargo actually produced to the path CMake declared.
# Rust prefixes GNU staticlibs with "lib" (libkrita_pigment_kernels.a) but not
# MSVC ones (krita_pigment_kernels.lib); accept whatever cargo emitted.
# Invoked as: cmake -DSRC_DIR=<release dir> -DDST=<declared output> -P this-file
if(NOT DEFINED SRC_DIR OR NOT DEFINED DST)
    message(FATAL_ERROR "copy-staticlib.cmake requires SRC_DIR and DST")
endif()
set(_found "")
foreach(_cand IN ITEMS
        libkrita_pigment_kernels.a
        krita_pigment_kernels.a
        krita_pigment_kernels.lib
        libkrita_pigment_kernels.lib)
    if(EXISTS "${SRC_DIR}/${_cand}")
        set(_found "${SRC_DIR}/${_cand}")
        break()
    endif()
endforeach()
if(NOT _found)
    file(GLOB _listing LIST_DIRECTORIES false "${SRC_DIR}/*krita_pigment_kernels*")
    message(FATAL_ERROR "Rust staticlib not found in ${SRC_DIR} (saw: ${_listing})")
endif()
file(COPY_FILE "${_found}" "${DST}" ONLY_IF_DIFFERENT)
message(STATUS "krita-pigment-kernels: ${_found} -> ${DST}")
