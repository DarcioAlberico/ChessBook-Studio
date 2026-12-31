# The two libraries in C and C++ that the launcher of the plugins loads.
cmake_minimum_required( VERSION 3.18 )
project( launcher_libraries C CXX )

# A machine without Microsoft's runtime of C++ has to load them too.
set( CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" )
foreach( KIND RUNTIME LIBRARY )
    # The compiler of Microsoft would put a folder more after a name without this.
    set( CMAKE_${KIND}_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin/$<0:>" )
endforeach()

set( ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../../.." )
add_subdirectory( "${ROOT}/internal/gumbo" gumbo )
# It has others, which are only made when asked for.
add_subdirectory( "${ROOT}/3rdparty" 3rdparty EXCLUDE_FROM_ALL )
add_custom_target( launcher_libraries ALL DEPENDS sigilgumbo hunspell )
