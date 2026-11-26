// Native PE mapper for Xbox Series (x86-64) images.
// Maps an image, applies relocations, binds every import through the shim registry, registers its unwind table and
// installs static TLS for the calling thread.
// Mapping never runs code from the image. Loader::initialise() is the one call that does: it sets up the module's TLS
// (slot, template and callbacks) and calls a DLL's entry point as DllMain.
// gta6rt_tls_host.dll must sit next to the executable; the loader reuses the module TLS index the OS assigns it.
#pragma once
#include <atomic>
#include <cstdint>
#include <filesystem>
#include <map>
#include <mutex>
#include <string>
#include <vector>

namespace rt {

enum class Binding { Shim, Host, Module, Unimplemented };

// No module TLS index has been assigned (matches TLS_OUT_OF_INDEXES without pulling <windows.h> into this header).
inline constexpr uint32_t kNoTlsIndex = 0xFFFFFFFFu;

// A lifecycle invariant failed after mapped code may have started. Continuing would risk unmapping code under a live
// thread or destroying a listener context still in use, so the runtime terminates with this explicit status.
inline constexpr int kLoaderFatalExitCode = 91;

struct ImportRecord {
    std::string dll;
    std::string name;   // "#123" for ordinals
    Binding binding;
};

struct Module {
    std::string name;
    std::filesystem::path path;
    uint8_t* base = nullptr;
    uint64_t preferred_base = 0;
    uint32_t size = 0;
    uint32_t entry_rva = 0;
    bool relocated = false;
    bool initialised = false;

    // The image's exception directory (.pdata), registered with RtlAddFunctionTable by load() so that exception
    // dispatch and stack walks can unwind through its frames. Removed when the loader is destroyed.
    void* function_table = nullptr;
    uint32_t function_count = 0;

    std::vector<ImportRecord> imports;
    std::map<std::string, void*> exports;           // by name, plus "#ordinal"
    std::map<std::string, std::string> forwarders;  // same keys, holding "module.symbol" for re-exports

    // Static TLS (IMAGE_DIRECTORY_ENTRY_TLS). load() installs tls_block in the calling thread and writes tls_index to
    // the image's _tls_index. tls_index names TEB->ThreadLocalStoragePointer[tls_index], the array
    // __declspec(thread) reads; it is not a TlsAlloc slot. The loader reserves the index by loading
    // gta6rt_tls_host.dll, so only one manually mapped TLS module can be live at a time; a second one is rejected
    // rather than sharing (and corrupting) the slot. tls_block/tls_saved_block describe the loading thread; the
    // process-wide thread dispatcher installs independent blocks for every later thread.
    uint32_t tls_index = kNoTlsIndex;
    void* tls_block = nullptr;         // calling thread's copy of the image's template
    void* tls_saved_block = nullptr;   // helper DLL block replaced in that thread, restored by ~Loader
    uint32_t tls_block_size = 0;       // raw template + zero fill
    const uint8_t* tls_template = nullptr;  // raw template in the mapped image
    uint32_t tls_raw_size = 0;
    uint32_t tls_zero_fill = 0;
};

class Loader {
public:
    // Also registers the module list with the shim registry, so an unimplemented import called under
    // LEONIDA_UNIMPLEMENTED=stop can name the module and RVA of its caller.
    explicit Loader(std::filesystem::path game_dir);
    Loader(const Loader&) = delete;
    Loader& operator=(const Loader&) = delete;
    // Restores the TLS slot for the calling thread. Loading and destruction must happen on the same thread. If game
    // threads are still alive, shutdown() refuses to detach and the destructor terminates the process with
    // kLoaderFatalExitCode: returning would destroy members while workers and the listener still use this object.
    ~Loader();

    // Loads an image and (recursively) the bundled modules it imports. Throws std::runtime_error on failure.
    // Must be called on the Loader's constructing thread. A failed outermost load rolls back every module it added,
    // including recursively mapped dependencies, and can be retried. Once initialisation begins, cache hits are
    // allowed but mapping an uncached module is rejected so notification dispatch sees an immutable graph.
    // Static TLS is installed here, before any image code can run; initialise() does not install it again.
    Module& load(const std::filesystem::path& image);

    const std::vector<Module*>& modules() const { return order_; }

    // The order initialise() runs modules in: each module after every module it imports (a cycle is broken at the
    // module that closed it). modules() is mapping order, which puts an importer before its imports.
    const std::vector<Module*>& initialisation_order() const { return init_order_; }

    // Runs each loaded module's TLS callbacks and then its DllMain(DLL_PROCESS_ATTACH), dependencies first.
    // Only DLLs get DllMain called: an EXE's entry point is the caller's to run. Throws on a corrupt TLS
    // directory, a TLS callback outside its image, or a DllMain that returns FALSE. A failed process attach is
    // terminal for this Loader: retrying could run a partially completed TLS/DllMain sequence twice.
    // Must be called on the Loader's constructing thread. TLS was already installed by load(), so this is safe
    // without a second install. Uncacheable new mappings are rejected after this begins.
    void initialise();

    // Calls the image's IMAGE_TLS_DIRECTORY64 callbacks in order. load() never runs image code; initialise() opts in
    // to process notifications and registers the process-wide thread dispatcher. No-op for images without callbacks.
    // Process detach uses nullptr for an orderly unload. Windows reserves a non-null value for process termination.
    void run_tls_callbacks(Module& m, uint32_t reason, void* reserved = nullptr);

    // Installs/removes this module's template copy in the calling thread's TEB slot. load() does this for its caller;
    // after initialise(), the thread dispatcher does it automatically for every new thread. Only one TLS module can
    // be installed in a thread. These do not run callbacks; the dispatcher orders TLS callbacks and DllMain notices.
    void install_tls_for_thread(Module& m);
    void uninstall_tls_for_thread(Module& m);

    // The module that owns the one reserved static-TLS slot, or nullptr when no loaded image has static TLS.
    Module* tls_module() const noexcept { return tls_module_; }
    bool thread_notifications_enabled() const noexcept { return notifications_registered_; }
    uint32_t thread_notification_errors() const noexcept {
        return notification_errors_.load(std::memory_order_acquire);
    }

    // Must be called on the Loader's constructing thread; a wrong-thread call returns false. Delivers
    // DLL_PROCESS_DETACH in Windows order, but only after every notified game thread has detached. Returns
    // false when game threads are still running; the destructor then terminates the process with
    // kLoaderFatalExitCode. Idempotent after success, and retryable while workers remain.
    bool shutdown() noexcept;

private:
    void initialise(Module& m);
    bool register_thread_notifications() noexcept;
    bool notify_dll_main(Module& m, uint32_t reason, void* reserved = nullptr);
    static void on_thread_notification(void* context, uint32_t reason) noexcept;
    void thread_attach() noexcept;
    void thread_detach() noexcept;
    Module& map_image(const std::filesystem::path& path);
    void initialize_tls(Module& m);
    void bind_imports(Module& m);
    void* resolve(Module& m, const std::string& dll, const std::string& name, uint16_t ordinal, bool by_ordinal);
    void* resolve_forwarder(const std::string& spec, Binding& binding, int depth);
    void parse_exports(Module& m);
    void protect_sections(Module& m);
    void register_unwind(Module& m);
    void discard_module(Module& m) noexcept;
    bool on_loading_thread() const noexcept;

    std::filesystem::path game_dir_;
    std::uint32_t loading_thread_id_ = 0;
    std::map<std::string, Module*> by_name_;  // lower-case file name
    std::vector<Module*> order_;       // mapping order; owns the modules
    std::vector<Module*> init_order_;  // dependencies first, see initialisation_order()
    Module* tls_module_ = nullptr;
    bool notifications_registered_ = false;
    std::atomic<uint32_t> active_threads_{0};
    std::atomic<uint32_t> notification_errors_{0};
    std::mutex initialisation_mutex_;
    std::mutex shutdown_mutex_;
    bool shutdown_complete_ = false;
    bool initialisation_started_ = false;
    bool initialisation_failed_ = false;
    bool load_in_progress_ = false;
};

std::string lower(std::string s);

}  // namespace rt
