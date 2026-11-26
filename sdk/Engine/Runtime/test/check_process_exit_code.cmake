# Runs a process and requires its exact exit status. CTest's WILL_FAIL accepts any nonzero status, which is too weak
# for mapped-game exit propagation (a crash must not pass a test that expects exit(23)).
if(NOT DEFINED TEST_EXECUTABLE)
  message(FATAL_ERROR "TEST_EXECUTABLE is required")
endif()
if(NOT DEFINED TEST_EXPECTED_EXIT_CODE)
  message(FATAL_ERROR "TEST_EXPECTED_EXIT_CODE is required")
endif()

# In script mode this CMake version exposes the original command line as CMAKE_ARGV0, CMAKE_ARGV1, ... rather than
# populating ARGN. Skip cmake's options and the script name, then forward the separator and game arguments verbatim.
set(process_args)
set(past_script FALSE)
math(EXPR last_argument "${CMAKE_ARGC} - 1")
foreach(index RANGE 0 ${last_argument})
  if(NOT DEFINED CMAKE_ARGV${index})
    continue()
  endif()
  set(argument "${CMAKE_ARGV${index}}")
  if(past_script)
    # The first "--" belongs to `cmake -P script -- ...`, not to the child process.
    if(NOT process_args AND argument STREQUAL "--")
      continue()
    endif()
    list(APPEND process_args "${argument}")
  elseif(argument STREQUAL CMAKE_CURRENT_LIST_FILE)
    set(past_script TRUE)
  endif()
endforeach()

execute_process(
  COMMAND "${TEST_EXECUTABLE}" ${process_args}
  RESULT_VARIABLE actual_exit_code
  OUTPUT_VARIABLE process_stdout
  ERROR_VARIABLE process_stderr
)

if(NOT "${actual_exit_code}" STREQUAL "${TEST_EXPECTED_EXIT_CODE}")
  message(FATAL_ERROR
    "expected exit code ${TEST_EXPECTED_EXIT_CODE}, got ${actual_exit_code}\n"
    "arguments: ${process_args}\n"
    "stdout:\n${process_stdout}\nstderr:\n${process_stderr}")
endif()
