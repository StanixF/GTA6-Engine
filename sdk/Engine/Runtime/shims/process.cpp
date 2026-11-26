// Process-level imports of a mapped executable: its command line and its way out.
//
// `gta6rt --run` calls a mapped EXE's entry point inside the gta6rt process. The EXE's CRT startup asks for its
// arguments and finally calls exit(); both go through the EXE's own import table, so they can be answered here:
//   - argv/argc and the command line are the game's (set by run_entry), not gta6rt's;
//   - exit(), _exit(), quick_exit(), ExitProcess() and abort() from the game end the game's run, not the host:
//     the exit code is recorded. An entry-thread exit ends that CRT thread for an orderly host shutdown; an exit
//     requested first by a worker ends the process so the entry thread cannot remain blocked. atexit handlers
//     and static destructors of the game are not run (its CRT shares the host's, whose process-wide atexit table
//     also holds gta6rt's own).
// Covered CRTs: the Universal CRT (api-ms-win-crt-runtime-l1-1-0.dll / ucrtbase.dll, what MSVC links; ucrtbased.dll in Debug) and
// msvcrt.dll (MinGW). Calls made inside host DLLs, not through the game's imports, are not seen here.
#include <windows.h>
#include <process.h>

#include <atomic>
#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <limits>
#include <string>
#include <vector>

#include "../src/pe_loader.h"
#include "process_shim.h"
#include "shims.h"

namespace rt::process {
namespace {

std::vector<std::string> g_args;
std::vector<std::wstring> g_wargs;
std::vector<char*> g_argv;
std::vector<wchar_t*> g_wargv;
std::string g_cmdline;
std::wstring g_wcmdline;
int g_argc = 0;
char** g_argv_ptr = nullptr;
wchar_t** g_wargv_ptr = nullptr;
char** g_env = nullptr;
wchar_t** g_wenv = nullptr;

// INT64_MIN cannot be a 32-bit Windows exit code, so one atomic publication carries both "still running" and the final
// code. A losing thread can never observe the old zero value while the winner is still publishing a nonzero code.
constexpr std::int64_t kRunning = INT64_MIN;
std::atomic<std::int64_t> g_exit_state{kRunning};
std::atomic<DWORD> g_entry_thread_id{0};

std::string quote(const std::string& a) {
    if (!a.empty() && a.find_first_of(" \t\"") == std::string::npos) return a;
    std::string out = "\"";
    for (char c : a) {
        if (c == '"') out += '\\';
        out += c;
    }
    return out + "\"";
}

std::wstring widen(const std::string& s) {
    int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, nullptr, 0);
    std::wstring w(n > 0 ? n - 1 : 0, L'\0');
    if (n > 1) MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, w.data(), n);
    return w;
}

[[noreturn]] void end_run(int code) {
    std::int64_t expected = kRunning;
    if (g_exit_state.compare_exchange_strong(expected, code, std::memory_order_acq_rel,
                                             std::memory_order_acquire)) {
        if (g_entry_thread_id.load(std::memory_order_acquire) == GetCurrentThreadId()) {
            // The entry thread was created by _beginthreadex. _endthreadex runs the host CRT's per-thread cleanup and
            // exits; Windows then delivers mapped TLS detach before signalling the handle that run_entry waits on.
            _endthreadex(static_cast<unsigned>(code));
        }
        // A worker won the exit race. Only the entry thread can finish the run in an orderly way; ending the process
        // here prevents that worker from exiting alone while the entry thread remains blocked forever.
        ExitProcess(static_cast<UINT>(code));
    }
    // The run is already over: this is game code running during host shutdown (an atexit handler the game
    // registered with the shared CRT calling exit again). Finish the process with the first published game exit code.
    const int published = static_cast<int>(g_exit_state.load(std::memory_order_acquire));
    ExitProcess(static_cast<UINT>(published));
}

// ---- the way out
void __cdecl game_exit(int code) { end_run(code); }
void __stdcall game_exit_process(UINT code) { end_run(static_cast<int>(code)); }
void __cdecl game_abort() {
    std::fprintf(stderr, "[rt] process: the game called abort()\n");
    end_run(3);  // the CRT's abort exit code
}

// ---- arguments
int* __cdecl game_p_argc() { return &g_argc; }
char*** __cdecl game_p_argv() { return &g_argv_ptr; }
wchar_t*** __cdecl game_p_wargv() { return &g_wargv_ptr; }
int __cdecl game_configure_argv(int) { return 0; }  // already parsed: run_entry set them
LPSTR __stdcall game_get_command_line_a() { return g_cmdline.data(); }
LPWSTR __stdcall game_get_command_line_w() { return g_wcmdline.data(); }
char** __cdecl game_p_acmdln_storage() {
    static char* p = nullptr;
    p = g_cmdline.data();
    return &p;
}
wchar_t** __cdecl game_p_wcmdln_storage() {
    static wchar_t* p = nullptr;
    p = g_wcmdline.data();
    return &p;
}

// msvcrt.dll: int __getmainargs(int* argc, char*** argv, char*** env, int expand, void* startinfo)
int __cdecl game_getmainargs(int* argc, char*** argv, char*** env, int, void*) {
    *argc = g_argc;
    *argv = g_argv_ptr;
    if (env) *env = g_env;
    return 0;
}
int __cdecl game_wgetmainargs(int* argc, wchar_t*** argv, wchar_t*** env, int, void*) {
    *argc = g_argc;
    *argv = g_wargv_ptr;
    if (env) *env = g_wenv;
    return 0;
}

struct EntryCall {
    void* entry;
};

using ImageEntryPoint = DWORD(WINAPI*)(void*);

unsigned __stdcall game_thread(void* p) {
    g_entry_thread_id.store(GetCurrentThreadId(), std::memory_order_release);
    const EntryCall call = *static_cast<EntryCall*>(p);
    try {
        // Loader::initialise() registered the process-wide TLS dispatcher before this thread was created. It has
        // already installed the owning module's TLS and delivered DLL_THREAD_ATTACH at the .CRT$XLC callback.
        // An EXE entry point (mainCRTStartup and friends) takes the PEB pointer and returns the process exit code.
        auto entry = reinterpret_cast<ImageEntryPoint>(call.entry);
        const DWORD code = entry(nullptr);
        end_run(static_cast<int>(code));  // returning from the entry point is an exit too
    } catch (const std::exception& e) {
        std::fprintf(stderr, "[rt] process: entry thread failed: %s\n", e.what());
        end_run(-1);
    } catch (...) {
        std::fprintf(stderr, "[rt] process: entry thread failed with a non-standard exception\n");
        end_run(-1);
    }
}

}  // namespace

void set_command_line(const std::string& program, const std::vector<std::string>& args) {
    g_args.clear();
    g_args.push_back(program);
    g_args.insert(g_args.end(), args.begin(), args.end());
    g_wargs.clear();
    g_cmdline.clear();
    for (auto& a : g_args) {
        g_wargs.push_back(widen(a));
        if (!g_cmdline.empty()) g_cmdline += ' ';
        g_cmdline += quote(a);
    }
    g_wcmdline = widen(g_cmdline);
    g_argv.clear();
    g_wargv.clear();
    for (auto& a : g_args) g_argv.push_back(a.data());
    for (auto& a : g_wargs) g_wargv.push_back(a.data());
    g_argv.push_back(nullptr);
    g_wargv.push_back(nullptr);
    g_argc = static_cast<int>(g_args.size());
    g_argv_ptr = g_argv.data();
    g_wargv_ptr = g_wargv.data();
    g_env = _environ;
    g_wenv = _wenviron;
}

int run_entry(Loader& loader, Module& module, void* entry, size_t stack_bytes) {
    if (!loader.thread_notifications_enabled()) {
        std::fprintf(stderr, "[rt] process: run_entry requires Loader::initialise() first\n");
        return -1;
    }
    const auto base = reinterpret_cast<std::uintptr_t>(module.base);
    const auto address = reinterpret_cast<std::uintptr_t>(entry);
    if (!module.base || address < base || address - base >= module.size) {
        std::fprintf(stderr, "[rt] process: entry point is outside the main module\n");
        return -1;
    }

    if (stack_bytes > std::numeric_limits<unsigned>::max()) {
        std::fprintf(stderr, "[rt] process: entry thread stack is too large\n");
        return -1;
    }

    g_exit_state.store(kRunning, std::memory_order_release);
    g_entry_thread_id.store(0, std::memory_order_release);
    EntryCall call{entry};
    unsigned thread_id = 0;
    const uintptr_t created = _beginthreadex(nullptr, static_cast<unsigned>(stack_bytes), game_thread, &call,
                                            STACK_SIZE_PARAM_IS_A_RESERVATION, &thread_id);
    if (!created) {
        std::fprintf(stderr, "[rt] process: _beginthreadex failed: %d\n", errno);
        return -1;
    }
    HANDLE thread = reinterpret_cast<HANDLE>(created);

    // Waiting for the thread handle proves that CRT cleanup and Windows TLS detach have finished before the Loader
    // can shut down. A worker that calls exit() ends the process directly, so this wait cannot be left stranded.
    const DWORD wait = WaitForSingleObject(thread, INFINITE);
    if (wait != WAIT_OBJECT_0) {
        std::fprintf(stderr, "[rt] process: waiting for the entry thread failed: %lu\n", GetLastError());
        std::fflush(stderr);
        // The call structure is on this stack. A failed wait gives no safe way to reclaim it while the thread may
        // still read it, so make this process-fatal instead of terminating only the thread and continuing.
        ExitProcess(static_cast<UINT>(-1));
    }
    CloseHandle(thread);
    if (wait != WAIT_OBJECT_0) return -1;
    const std::int64_t state = g_exit_state.load(std::memory_order_acquire);
    return state == kRunning ? -1 : static_cast<int>(state);
}

}  // namespace rt::process

namespace {
using namespace rt::process;
#define UCRT(dll) \
    {dll, "exit", reinterpret_cast<void*>(&game_exit)}, {dll, "_exit", reinterpret_cast<void*>(&game_exit)}, \
    {dll, "_Exit", reinterpret_cast<void*>(&game_exit)}, {dll, "quick_exit", reinterpret_cast<void*>(&game_exit)}, \
    {dll, "abort", reinterpret_cast<void*>(&game_abort)}, {dll, "__p___argc", reinterpret_cast<void*>(&game_p_argc)}, \
    {dll, "__p___argv", reinterpret_cast<void*>(&game_p_argv)}, \
    {dll, "__p___wargv", reinterpret_cast<void*>(&game_p_wargv)}, \
    {dll, "_configure_narrow_argv", reinterpret_cast<void*>(&game_configure_argv)}, \
    {dll, "_configure_wide_argv", reinterpret_cast<void*>(&game_configure_argv)}, \
    {dll, "__p__acmdln", reinterpret_cast<void*>(&game_p_acmdln_storage)}, \
    {dll, "__p__wcmdln", reinterpret_cast<void*>(&game_p_wcmdln_storage)}
}  // namespace

SHIM_TABLE(process,
    UCRT("api-ms-win-crt-runtime-l1-1-0.dll"),
    UCRT("ucrtbase.dll"),
    UCRT("ucrtbased.dll"),  // the Debug UCRT: a Debug build of the stand-in game (run_tiny_game) links it
    {"msvcrt.dll", "exit", reinterpret_cast<void*>(&game_exit)},
    {"msvcrt.dll", "_exit", reinterpret_cast<void*>(&game_exit)},
    {"msvcrt.dll", "abort", reinterpret_cast<void*>(&game_abort)},
    {"msvcrt.dll", "__getmainargs", reinterpret_cast<void*>(&game_getmainargs)},
    {"msvcrt.dll", "__wgetmainargs", reinterpret_cast<void*>(&game_wgetmainargs)},
    {"kernel32.dll", "ExitProcess", reinterpret_cast<void*>(&game_exit_process)},
    {"kernel32.dll", "GetCommandLineA", reinterpret_cast<void*>(&game_get_command_line_a)},
    {"kernel32.dll", "GetCommandLineW", reinterpret_cast<void*>(&game_get_command_line_w)},
);
