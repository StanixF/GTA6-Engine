// Stand-in engine for the launcher's supervision tests. It contains no game
// data and implements only what the launcher supervises: a root process that
// may exit at once after relaunching itself, and a generation that emits the
// engine's FPS line once a second before returning a chosen status.
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <thread>

namespace {

unsigned environment_number(const wchar_t* name, unsigned fallback) {
    const wchar_t* value = _wgetenv(name);
    if (!value || !*value) return fallback;
    return static_cast<unsigned>(_wtoi(value));
}

std::wstring executable_path() {
    wchar_t buffer[32768]{};
    const DWORD length = GetModuleFileNameW(nullptr, buffer, static_cast<DWORD>(std::size(buffer)));
    return std::wstring(buffer, length);
}

}  // namespace

int main() {
    const unsigned seconds = environment_number(L"FAKE_SECONDS", 2);
    const unsigned exit_code = environment_number(L"FAKE_CHILD_EXIT", 0);

    if (!_wgetenv(L"FAKE_CHILD") && environment_number(L"FAKE_SPAWN_CHILD", 0) == 1) {
        _putenv_s("FAKE_CHILD", "1");
        const std::wstring executable = executable_path();
        const intptr_t child = _wspawnl(_P_NOWAIT, executable.c_str(), executable.c_str(), nullptr);
        std::printf("fake root %lu spawned child %lld\n",
                    static_cast<unsigned long>(GetCurrentProcessId()),
                    static_cast<long long>(child));
        std::fflush(stdout);
        return static_cast<int>(environment_number(L"FAKE_ROOT_EXIT", 0));
    }

    std::printf("fake config seconds=%u code=%u\n", seconds, exit_code);
    std::fflush(stdout);
    for (unsigned second = 1; second <= seconds; ++second) {
        std::printf("INFO gta6_graphics::host: 60.0 fps, 16.7 ms/frame (fake); 1.0 on the GPU\n");
        std::fflush(stdout);
        std::this_thread::sleep_for(std::chrono::seconds(1));
    }
    return static_cast<int>(exit_code);
}
