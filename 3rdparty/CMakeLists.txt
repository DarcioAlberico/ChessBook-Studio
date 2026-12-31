project(3rdparty)

# The paths in cmake/hunspell.cmake are relative to this directory.

IF(MSVC)
    add_definitions( /D_CRT_SECURE_NO_WARNINGS /DUNICODE /D_UNICODE )
ENDIF()

include(${CMAKE_CURRENT_SOURCE_DIR}/cmake/hunspell.cmake)
