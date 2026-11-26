// The game's command line and exit, for `gta6rt --run` (shims/process.cpp).
#pragma once
#include <cstddef>
#include <string>
#include <vector>

namespace rt {
class Loader;
struct Module;
}  // namespace rt

namespace rt::process {

// What the game sees as argv[0..] and GetCommandLine: `program` then `args`, quoted where needed.
void set_command_line(const std::string& program, const std::vector<std::string>& args);

// Runs a mapped EXE's entry point on a _beginthreadex thread with `stack_bytes` of reserved stack and returns the
// game's exit code: the entry point's return value, or what it passed to exit/ExitProcess (3 for abort). The host CRT's
// per-thread setup/cleanup and Loader::initialise()'s dispatcher both run before the image is destroyed.
// DLL_THREAD_ATTACH/DETACH cover every game thread. Returns only after the entry thread and its TLS detach have
// finished; a worker that calls exit() ends the process directly and bypasses the entry thread's orderly return.
int run_entry(Loader& loader, Module& module, void* entry, std::size_t stack_bytes = 8u << 20);

}  // namespace rt::process
