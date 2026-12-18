# Target helpers for a product's own tests and benchmarks, shared by the source tree and an installed
# SDK (docs/SDK.md). The files they compile into a product's executables are found through global
# properties that whichever of the two is in use has set - KEEL_SDK_TEST_MAIN, KEEL_SDK_BENCH_MAIN
# and KEEL_SDK_GUARD_SOURCE (cmake/keel_module.cmake in the tree, KeelConfig.cmake when installed) -
# so that one copy of each helper serves both, and neither reaches for KEEL_ROOT.

include_guard(GLOBAL)

# _keel_sdk_file(<out> <property>): the file a helper compiles in, or a configure error naming what
# is missing rather than a compile error about an empty path.
function(_keel_sdk_file out property)
  get_property(value GLOBAL PROPERTY ${property})
  if(NOT value)
    message(FATAL_ERROR "Keel: ${property} is not set; use Keel through find_package(Keel) or from its source tree (docs/SDK.md)")
  endif()
  set(${out} "${value}" PARENT_SCOPE)
endfunction()

# keel_test_timeout(<out> <seconds>): a suite's time limit, four times longer in a sanitizer build. A limit is
# there to catch a suite that hangs, not to measure its speed. AddressSanitizer runs a suite three to five times
# slower, and about fifteen times slower for one that feeds an instance a great many small blocks: High Wired
# Nerves' intelligence suite took 15 to 17 s in the compiler legs and 303 s under the sanitizer on 2026-10-03,
# where the limit was 300 s for every build. An installed SDK leaves KEEL_SANITIZE unset, and keeps the limit
# it is given.
function(keel_test_timeout out seconds)
  if(DEFINED KEEL_SANITIZE AND NOT KEEL_SANITIZE STREQUAL "" AND NOT KEEL_SANITIZE STREQUAL "none")
    math(EXPR seconds "${seconds} * 4")
  endif()
  set(${out} ${seconds} PARENT_SCOPE)
endfunction()

# keel_add_test(<name> SOURCES <file>... [DEPENDS <target>...])
# A test executable using the Keel test harness. In the Guarded configuration the RT guard's
# allocation interposition is compiled into the executable (RS-8). Its limit is 300 s, four times that
# in a sanitizer build (keel_test_timeout).
function(keel_add_test NAME)
  cmake_parse_arguments(KT "" "" "SOURCES;DEPENDS" ${ARGN})
  _keel_sdk_file(test_main KEEL_SDK_TEST_MAIN)
  _keel_sdk_file(guard_source KEEL_SDK_GUARD_SOURCE)
  add_executable(${NAME} ${KT_SOURCES} "${test_main}" "$<$<CONFIG:Guarded>:${guard_source}>")
  target_link_libraries(${NAME} PRIVATE keel::testing keel::base ${KT_DEPENDS})
  keel_target_defaults(${NAME})
  add_test(NAME ${NAME} COMMAND ${NAME})
  keel_test_timeout(timeout 300)
  set_tests_properties(${NAME} PROPERTIES TIMEOUT ${timeout})
endfunction()

# keel_add_bench(<name> SOURCES <file>... [DEPENDS <target>...])
function(keel_add_bench NAME)
  cmake_parse_arguments(KB "" "" "SOURCES;DEPENDS" ${ARGN})
  _keel_sdk_file(bench_main KEEL_SDK_BENCH_MAIN)
  _keel_sdk_file(guard_source KEEL_SDK_GUARD_SOURCE)
  add_executable(${NAME} ${KB_SOURCES} "${bench_main}" "$<$<CONFIG:Guarded>:${guard_source}>")
  target_link_libraries(${NAME} PRIVATE keel::bench keel::base ${KB_DEPENDS})
  keel_target_defaults(${NAME})
  set_property(GLOBAL APPEND PROPERTY KEEL_BENCHMARKS ${NAME})
endfunction()
