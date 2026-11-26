// Process-wide thread notifications for manually mapped images.
//
// Windows calls static TLS callbacks for every thread, including threads created by mapped game code. The runtime uses
// one callback in its own image to dispatch those notifications to the active Loader. Keeping this boundary in the EXE
// leaves gta6rt_tls_host.dll with one job only: reserving a module TLS index.
#pragma once
#include <cstdint>

namespace rt::threads {

using Notification = void (*)(void* context, std::uint32_t reason) noexcept;

// Installs or clears the current listener. Installing a different listener while one is active is rejected.
// Clearing waits for in-flight notifications to finish. A listener cannot install or clear itself from inside its
// callback: waiting there would deadlock on the very call being drained.
// Returns false when another listener owns the process, a different listener is cleared, or called from a callback.
bool set_listener(void* context, Notification notification) noexcept;

// True while this thread is inside the process-wide notification callback. Loader lifecycle operations reject this
// case instead of waiting for the callback that is currently calling them.
bool in_notification() noexcept;

}  // namespace rt::threads
