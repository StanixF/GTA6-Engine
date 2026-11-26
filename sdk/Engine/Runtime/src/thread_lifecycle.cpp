#include "thread_lifecycle.h"

#include <windows.h>
#include <intrin.h>

namespace rt::threads {
namespace {

// The callback runs after the usual MSVC TLS callbacks: .CRT$XLC sorts after .CRT$XLB, where the CRT's thread setup
// lives. It therefore may call ordinary runtime code without running ahead of the host CRT's per-thread initialisation.
SRWLOCK g_listener_lock = SRWLOCK_INIT;
void* g_context = nullptr;
Notification g_notification = nullptr;
volatile LONG g_active_calls = 0;
thread_local unsigned g_notification_depth = 0;

// A used TLS variable keeps the TLS directory in executables that link this translation unit.
__declspec(thread) unsigned char g_lifecycle_anchor = 0;

void NTAPI on_thread(PVOID, DWORD reason, PVOID) {
    if (reason != DLL_THREAD_ATTACH && reason != DLL_THREAD_DETACH) return;

    AcquireSRWLockShared(&g_listener_lock);
    void* const context = g_context;
    Notification const notification = g_notification;
    if (notification) InterlockedIncrement(&g_active_calls);
    ReleaseSRWLockShared(&g_listener_lock);
    if (!notification) return;

    ++g_notification_depth;
    notification(context, static_cast<std::uint32_t>(reason));
    --g_notification_depth;
    InterlockedDecrement(&g_active_calls);
}

}  // namespace

bool set_listener(void* context, Notification notification) noexcept {
    if (g_notification_depth != 0) return false;
    g_lifecycle_anchor = 1;
    AcquireSRWLockExclusive(&g_listener_lock);
    if (notification) {
        if (g_notification && (g_context != context || g_notification != notification)) {
            ReleaseSRWLockExclusive(&g_listener_lock);
            return false;
        }
        g_context = context;
        g_notification = notification;
        ReleaseSRWLockExclusive(&g_listener_lock);
        return true;
    }

    if (g_notification && g_context != context) {
        ReleaseSRWLockExclusive(&g_listener_lock);
        return false;
    }
    g_context = nullptr;
    g_notification = nullptr;
    ReleaseSRWLockExclusive(&g_listener_lock);

    while (InterlockedCompareExchange(&g_active_calls, 0, 0) != 0) YieldProcessor();
    return true;
}

bool in_notification() noexcept { return g_notification_depth != 0; }

#pragma section(".CRT$XLC", read)
extern "C" __declspec(allocate(".CRT$XLC")) PIMAGE_TLS_CALLBACK gta6rt_thread_notification = on_thread;
#pragma comment(linker, "/INCLUDE:gta6rt_thread_notification")

}  // namespace rt::threads
