// Tiny fixture DLL for the loader's static-TLS test. It is ordinary test code, not game content.
//
// __declspec(thread) makes the compiler read TEB->ThreadLocalStoragePointer[_tls_index], so the exported getter only
// works when the loader has written a real module TLS index into AddressOfIndex and installed a copy of the template
// in that slot. The callback is registered in .CRT$XLB (the linker's TLS callback array); the loader must only run it
// through run_tls_callbacks.
#include <windows.h>
#include <intrin.h>

#include <atomic>
#include <cstring>
#include <stdexcept>

namespace {

__declspec(thread) int g_tls_value = 7;

int g_callback_count = 0;
int g_attach_count = 0;
int g_detach_count = 0;
int g_thread_attach_count = 0;
int g_thread_detach_count = 0;
int g_thread_detach_tls_value = 0;
DWORD g_last_reason = 0;
PVOID g_callback_base = nullptr;
PVOID g_callback_reserved = reinterpret_cast<PVOID>(1);
int g_dllmain_count = 0;
int g_dllmain_process_attach = 0;
int g_dllmain_process_detach = 0;
int g_dllmain_thread_attach = 0;
int g_dllmain_thread_detach = 0;
PVOID g_dllmain_caller = nullptr;
DWORD g_dllmain_thread = 0;
PVOID g_entry_tls_block = nullptr;
PVOID g_worker_tls_block = nullptr;
int g_worker_before = 0;
int g_worker_after = 0;
HANDLE g_blocking_worker = nullptr;
HANDLE g_blocking_stop = nullptr;
std::atomic<bool> g_blocking_entered{false};
HANDLE g_dllmain_worker = nullptr;
int g_dllmain_worker_tls_value = 0;
HANDLE g_detach_worker = nullptr;
HANDLE g_detach_stop = nullptr;
std::atomic<bool> g_detach_entered{false};

bool env_enabled(const wchar_t* name) {
    wchar_t value[8] = {};
    return GetEnvironmentVariableW(name, value, 8) == 1 && value[0] == L'1';
}

bool env_equals(const wchar_t* name, const char* expected) {
    wchar_t value[16] = {};
    if (GetEnvironmentVariableW(name, value, 16) == 0) return false;
    char narrow[16] = {};
    for (int i = 0; i < 16 && value[i]; ++i) narrow[i] = static_cast<char>(value[i]);
    return std::strcmp(narrow, expected) == 0;
}

void NTAPI tls_callback(PVOID base, DWORD reason, PVOID reserved) {
    ++g_callback_count;
    g_last_reason = reason;
    g_callback_base = base;
    g_callback_reserved = reserved;
    if (reason == DLL_PROCESS_ATTACH) ++g_attach_count;
    if (reason == DLL_PROCESS_DETACH) ++g_detach_count;
    if (reason == DLL_THREAD_ATTACH) {
        ++g_thread_attach_count;
        if (env_enabled(L"LEONIDA_TLS_THREAD_ATTACH_THROW"))
            throw std::runtime_error("synthetic TLS thread-attach failure");
    }
    if (reason == DLL_THREAD_DETACH) {
        ++g_thread_detach_count;
        g_thread_detach_tls_value = g_tls_value;
    }
}

}  // namespace

#pragma section(".CRT$XLB", read)
__declspec(allocate(".CRT$XLB")) PIMAGE_TLS_CALLBACK g_tls_callback = tls_callback;

extern "C" __declspec(dllexport) int __cdecl tiny_tls_get() { return g_tls_value; }
extern "C" __declspec(dllexport) void __cdecl tiny_tls_set(int value) { g_tls_value = value; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_plain() { return 123; }

extern "C" __declspec(dllexport) int __cdecl tiny_tls_callback_count() { return g_callback_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_attach_count() { return g_attach_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_detach_count() { return g_detach_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_thread_attach_count() { return g_thread_attach_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_thread_detach_count() { return g_thread_detach_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_thread_detach_tls_value() { return g_thread_detach_tls_value; }
extern "C" __declspec(dllexport) DWORD __cdecl tiny_tls_last_reason() { return g_last_reason; }
extern "C" __declspec(dllexport) PVOID __cdecl tiny_tls_callback_base() { return g_callback_base; }
extern "C" __declspec(dllexport) PVOID __cdecl tiny_tls_callback_reserved() { return g_callback_reserved; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_count() { return g_dllmain_count; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_process_attach() { return g_dllmain_process_attach; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_process_detach() { return g_dllmain_process_detach; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_thread_attach() { return g_dllmain_thread_attach; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_thread_detach() { return g_dllmain_thread_detach; }
extern "C" __declspec(dllexport) PVOID __cdecl tiny_tls_dllmain_caller() { return g_dllmain_caller; }
extern "C" __declspec(dllexport) DWORD __cdecl tiny_tls_dllmain_thread() { return g_dllmain_thread; }
extern "C" __declspec(dllexport) PVOID __cdecl tiny_tls_entry_block() { return g_entry_tls_block; }
extern "C" __declspec(dllexport) PVOID __cdecl tiny_tls_worker_block() { return g_worker_tls_block; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_worker_before() { return g_worker_before; }
extern "C" __declspec(dllexport) int __cdecl tiny_tls_worker_after() { return g_worker_after; }

DWORD WINAPI blocking_worker(void*) {
    g_blocking_entered.store(true, std::memory_order_release);
    WaitForSingleObject(g_blocking_stop, INFINITE);
    return 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_start_blocking_worker() {
    if (g_blocking_worker) return 1;
    g_blocking_stop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!g_blocking_stop) return 2;
    g_blocking_entered.store(false, std::memory_order_release);
    g_blocking_worker = CreateThread(nullptr, 0, blocking_worker, nullptr, 0, nullptr);
    if (!g_blocking_worker) {
        CloseHandle(g_blocking_stop);
        g_blocking_stop = nullptr;
        return 3;
    }
    return 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_blocking_worker_entered() {
    return g_blocking_entered.load(std::memory_order_acquire) ? 1 : 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_stop_blocking_worker() {
    if (!g_blocking_worker) return 1;
    SetEvent(g_blocking_stop);
    if (WaitForSingleObject(g_blocking_worker, INFINITE) != WAIT_OBJECT_0) return 2;
    CloseHandle(g_blocking_worker);
    CloseHandle(g_blocking_stop);
    g_blocking_worker = nullptr;
    g_blocking_stop = nullptr;
    return 0;
}

DWORD WINAPI detach_worker(void*) {
    g_detach_entered.store(true, std::memory_order_release);
    WaitForSingleObject(g_detach_stop, INFINITE);
    return 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_detach_worker_entered() {
    return g_detach_entered.load(std::memory_order_acquire) ? 1 : 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_stop_detach_worker() {
    if (!g_detach_worker) return 1;
    SetEvent(g_detach_stop);
    if (WaitForSingleObject(g_detach_worker, INFINITE) != WAIT_OBJECT_0) return 2;
    CloseHandle(g_detach_worker);
    CloseHandle(g_detach_stop);
    g_detach_worker = nullptr;
    g_detach_stop = nullptr;
    return 0;
}

DWORD WINAPI dllmain_worker(void*) {
    // This runs only after Loader::initialise() has finished every process-attach notification. If its TLS callback
    // had missed the attach sequence, this value could still be initialized but DllMain's notice would be absent.
    g_dllmain_worker_tls_value = g_tls_value;
    return 0;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_dllmain_worker_tls_value() {
    return g_dllmain_worker_tls_value;
}

extern "C" __declspec(dllexport) int __cdecl tiny_tls_wait_dllmain_worker() {
    if (!g_dllmain_worker) return 1;
    const DWORD wait = WaitForSingleObject(g_dllmain_worker, INFINITE);
    if (wait != WAIT_OBJECT_0) return 2;
    CloseHandle(g_dllmain_worker);
    g_dllmain_worker = nullptr;
    return 0;
}

DWORD WINAPI tls_worker(void*) {
    g_worker_tls_block = &g_tls_value;
    g_worker_before = g_tls_value;
    g_tls_value = 77;
    g_worker_after = g_tls_value;
    return 0;
}

// A real mapped entry point for run_entry: it creates its own worker, so the test cannot accidentally install that
// worker's TLS itself. Both threads must be covered by the runtime's process-wide notification callback.
extern "C" __declspec(dllexport) DWORD WINAPI tiny_tls_entry(void*) {
    g_entry_tls_block = &g_tls_value;
    if (g_tls_value != 7) return 94;
    g_tls_value = 31415;
    HANDLE worker = CreateThread(nullptr, 0, tls_worker, nullptr, 0, nullptr);
    if (!worker) return 98;
    const DWORD wait = WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
    if (wait != WAIT_OBJECT_0) return 99;
    if (!g_worker_tls_block || g_worker_tls_block == g_entry_tls_block) return 96;
    if (g_worker_before != 7 || g_worker_after != 77 || g_tls_value != 31415) return 97;
    return 0;
}

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    ++g_dllmain_count;
    g_dllmain_caller = _ReturnAddress();
    g_dllmain_thread = GetCurrentThreadId();
    if (reason == DLL_PROCESS_ATTACH) ++g_dllmain_process_attach;
    if (reason == DLL_PROCESS_DETACH) ++g_dllmain_process_detach;
    if (reason == DLL_THREAD_ATTACH) ++g_dllmain_thread_attach;
    if (reason == DLL_THREAD_DETACH) ++g_dllmain_thread_detach;
    if (reason == DLL_PROCESS_ATTACH) {
        if (!g_dllmain_worker && env_enabled(L"LEONIDA_TLS_DLLMAIN_THREAD"))
            g_dllmain_worker = CreateThread(nullptr, 0, dllmain_worker, nullptr, 0, nullptr);
        if (env_enabled(L"LEONIDA_TLS_DLLMAIN_BLOCKING_THREAD")) tiny_tls_start_blocking_worker();
        if (env_equals(L"LEONIDA_TLS_DLLMAIN_RESULT", "false")) return FALSE;
        if (env_equals(L"LEONIDA_TLS_DLLMAIN_RESULT", "throw"))
            throw std::runtime_error("synthetic DllMain process-attach failure");
    }
    if (reason == DLL_PROCESS_DETACH && env_enabled(L"LEONIDA_TLS_PROCESS_DETACH_THREAD") && !g_detach_worker) {
        g_detach_entered.store(false, std::memory_order_release);
        g_detach_stop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        if (g_detach_stop)
            g_detach_worker = CreateThread(nullptr, 0, detach_worker, nullptr, 0, nullptr);
        if (!g_detach_worker && g_detach_stop) {
            CloseHandle(g_detach_stop);
            g_detach_stop = nullptr;
        }
    }
    return TRUE;
}
