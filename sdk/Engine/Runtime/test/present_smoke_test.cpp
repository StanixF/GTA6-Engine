// Synthetic fullscreen presentation diagnostic. It needs a visible Windows desktop and a Vulkan GPU, but no
// game files, shaders, root signatures or pipelines. It presents one known clear colour 60 times.
#include "../shims/d3d12_com.h"

#include <cstdio>

namespace {

constexpr wchar_t kWindowClass[] = L"LeonidaPresentSmoke";

LRESULT CALLBACK window_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    switch (message) {
    case WM_CLOSE:
        // The diagnostic owns this short-lived fullscreen window and destroys it after the 60-frame run.
        // Ignore Alt+F4/WM_CLOSE so an accidental close cannot invalidate the measurement midway.
        return 0;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    default:
        return DefWindowProcW(window, message, wparam, lparam);
    }
}

bool create_window(HWND& window) {
    WNDCLASSW wc{};
    wc.lpfnWndProc = window_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kWindowClass;
    wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
    if (!RegisterClassW(&wc)) return false;

    const POINT origin{0, 0};
    const HMONITOR monitor = MonitorFromPoint(origin, MONITOR_DEFAULTTOPRIMARY);
    MONITORINFO monitor_info{sizeof(monitor_info)};
    if (!monitor || !GetMonitorInfoW(monitor, &monitor_info)) {
        UnregisterClassW(kWindowClass, wc.hInstance);
        return false;
    }
    const RECT screen = monitor_info.rcMonitor;
    const int width = screen.right - screen.left, height = screen.bottom - screen.top;
    window = CreateWindowExW(WS_EX_TOPMOST, kWindowClass, L"Leonida Vulkan fullscreen clear/present smoke", WS_POPUP,
                             screen.left, screen.top, width, height, nullptr, nullptr, wc.hInstance, nullptr);
    if (!window) {
        UnregisterClassW(kWindowClass, wc.hInstance);
        return false;
    }
    ShowWindow(window, SW_SHOW);
    UpdateWindow(window);
    SetForegroundWindow(window);
    return true;
}

}  // namespace

int main() {
    HWND window = nullptr;
    if (!create_window(window)) {
        std::fprintf(stderr, "present-smoke: FAIL could not create the Win32 window\n");
        return 1;
    }

    MSG message{};
    while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }

    // This diagnostic's zero-error verdict is meaningful only when the Khronos messenger actually observed the run.
    if (!SetEnvironmentVariableW(L"LEONIDA_VK_VALIDATION", L"1")) {
        std::fprintf(stderr, "present-smoke: FAIL could not enable Vulkan validation\n");
        DestroyWindow(window);
        UnregisterClassW(kWindowClass, GetModuleHandleW(nullptr));
        return 1;
    }

    rt::d3d12::PresentationSmokeResult result{};
    const HRESULT hr = rt::d3d12::run_clear_present_smoke(window, 60, result);
    const bool passed = SUCCEEDED(hr) && !result.failure && result.frames_presented == 60 &&
                        result.frames_verified == 60 && result.validation_errors == 0 && IsWindowVisible(window);
    if (passed) {
        std::printf("present-smoke: PASS frames_presented=%u frames_verified=%u %ux%u format=%d validation_errors=%u\n",
                    result.frames_presented, result.frames_verified, result.width, result.height,
                    static_cast<int>(result.swapchain_format), result.validation_errors);
    } else {
        std::fprintf(stderr,
                     "present-smoke: FAIL hr=0x%08lx stage=%s frames_presented=%u frames_verified=%u "
                     "%ux%u format=%d validation_errors=%u\n",
                     static_cast<unsigned long>(hr), result.failure ? result.failure : "unknown", result.frames_presented,
                     result.frames_verified, result.width, result.height,
                     static_cast<int>(result.swapchain_format), result.validation_errors);
    }

    DestroyWindow(window);
    UnregisterClassW(kWindowClass, GetModuleHandleW(nullptr));
    return passed ? 0 : 1;
}
