// End-to-end checks for the loader's static TLS, against locally built fixtures.
//
// tiny_tls.dll has a __declspec(thread) variable, a TLS callback in .CRT$XLB and a DllMain that counts calls. The test
// proves that load() installs the TLS template and index without running image code, then that initialise() registers
// the production dispatcher for process and thread notices, including threads created by the mapped entry point.
//
// The loader reserves its module TLS index with gta6rt_tls_host.dll, so that DLL must sit next to this EXE; CTest
// builds and places both in the build directory. No game files are needed and no real package DLL is mapped.
#include <windows.h>
#include <intrin.h>
#include <process.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

#include "pe_loader.h"
#include "../shims/process_shim.h"

namespace {

namespace fs = std::filesystem;

int g_checks = 0;
int g_failures = 0;

void check(bool condition, const char* what) {
    ++g_checks;
    std::printf("%s %s\n", condition ? "PASS" : "FAIL", what);
    if (!condition) ++g_failures;
}

std::vector<uint8_t> read_file(const fs::path& path) {
    std::ifstream f(path, std::ios::binary);
    if (!f) throw std::runtime_error("cannot open " + path.string());
    return {std::istreambuf_iterator<char>(f), {}};
}

void write_file(const fs::path& path, const void* data, size_t size) {
    std::ofstream f(path, std::ios::binary | std::ios::trunc);
    if (!f) throw std::runtime_error("cannot create " + path.string());
    f.write(static_cast<const char*>(data), static_cast<std::streamsize>(size));
    if (!f) throw std::runtime_error("cannot write " + path.string());
}

struct TempDir {
    fs::path path;
    TempDir() {
        path = fs::temp_directory_path() / ("leonida_loader_tls_test_" + std::to_string(GetCurrentProcessId()));
        std::error_code ec;
        fs::remove_all(path, ec);
        fs::create_directories(path);
    }
    ~TempDir() {
        std::error_code ec;
        fs::remove_all(path, ec);
    }
    TempDir(const TempDir&) = delete;
    TempDir& operator=(const TempDir&) = delete;
};

const IMAGE_TLS_DIRECTORY64* mapped_tls(const rt::Module& m) {
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(m.base);
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(m.base + dos->e_lfanew);
    const auto& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_TLS];
    if (!dir.Size || !dir.VirtualAddress) return nullptr;
    return reinterpret_cast<const IMAGE_TLS_DIRECTORY64*>(m.base + dir.VirtualAddress);
}

const IMAGE_RUNTIME_FUNCTION_ENTRY* mapped_pdata(const rt::Module& m, uint32_t* count) {
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(m.base);
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(m.base + dos->e_lfanew);
    const auto& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXCEPTION];
    *count = dir.Size / sizeof(IMAGE_RUNTIME_FUNCTION_ENTRY);
    if (!dir.Size || !dir.VirtualAddress) return nullptr;
    return reinterpret_cast<const IMAGE_RUNTIME_FUNCTION_ENTRY*>(m.base + dir.VirtualAddress);
}

// The runtime's process-wide TLS dispatcher is the production seam: after initialise(), every new thread receives the
// mapped template and its callbacks without test-side installation.
void** module_tls_slots() { return reinterpret_cast<void**>(__readgsqword(0x58)); }

template <class Fn>
Fn find_export(const rt::Module& m, const char* name) {
    const auto it = m.exports.find(name);
    if (it == m.exports.end()) throw std::runtime_error(std::string("missing export ") + name);
    return reinterpret_cast<Fn>(it->second);
}

// Writes copies of the fixture with one optional-header data directory zeroed. Relocations and headers are intact.
fs::path copy_without_directory(const fs::path& source, const fs::path& destination, size_t directory) {
    std::vector<uint8_t> bytes = read_file(source);
    auto* dos = reinterpret_cast<IMAGE_DOS_HEADER*>(bytes.data());
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    nt->OptionalHeader.DataDirectory[directory].VirtualAddress = 0;
    nt->OptionalHeader.DataDirectory[directory].Size = 0;
    write_file(destination, bytes.data(), bytes.size());
    return destination;
}

fs::path copy_with_invalid_exports(const fs::path& source, const fs::path& destination) {
    std::vector<uint8_t> bytes = read_file(source);
    auto* dos = reinterpret_cast<IMAGE_DOS_HEADER*>(bytes.data());
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    auto& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXPORT];
    dir.VirtualAddress = nt->OptionalHeader.SizeOfImage;
    dir.Size = sizeof(IMAGE_EXPORT_DIRECTORY);
    write_file(destination, bytes.data(), bytes.size());
    return destination;
}

fs::path copy_without_tls_index(const fs::path& source, const fs::path& destination) {
    std::vector<uint8_t> bytes = read_file(source);
    auto* dos = reinterpret_cast<IMAGE_DOS_HEADER*>(bytes.data());
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    const auto& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_TLS];
    auto* sec = IMAGE_FIRST_SECTION(nt);
    for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; ++i, ++sec) {
        const uint64_t span = sec->Misc.VirtualSize ? sec->Misc.VirtualSize : sec->SizeOfRawData;
        if (dir.VirtualAddress < sec->VirtualAddress || dir.VirtualAddress - sec->VirtualAddress > span) continue;
        const size_t rva_offset = static_cast<size_t>(dir.VirtualAddress - sec->VirtualAddress);
        if (rva_offset + offsetof(IMAGE_TLS_DIRECTORY64, AddressOfIndex) + sizeof(uint64_t) > span)
            throw std::runtime_error("fixture TLS index field is outside its section");
        const size_t file_offset = sec->PointerToRawData + rva_offset +
                                   offsetof(IMAGE_TLS_DIRECTORY64, AddressOfIndex);
        std::memset(bytes.data() + file_offset, 0, sizeof(uint64_t));
        write_file(destination, bytes.data(), bytes.size());
        return destination;
    }
    throw std::runtime_error("fixture TLS directory is outside every section");
}

size_t raw_offset_for_rva(const std::vector<uint8_t>& bytes, uint32_t rva, size_t size) {
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(bytes.data());
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    const auto* sec = IMAGE_FIRST_SECTION(nt);
    for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; ++i, ++sec) {
        const uint64_t span = sec->Misc.VirtualSize ? sec->Misc.VirtualSize : sec->SizeOfRawData;
        if (rva < sec->VirtualAddress || rva - sec->VirtualAddress > span) continue;
        const size_t within = static_cast<size_t>(rva - sec->VirtualAddress);
        if (within > sec->SizeOfRawData || size > sec->SizeOfRawData - within ||
            sec->PointerToRawData > bytes.size() || within > bytes.size() - sec->PointerToRawData ||
            size > bytes.size() - sec->PointerToRawData - within)
            throw std::runtime_error("fixture RVA does not have enough file-backed data");
        return static_cast<size_t>(sec->PointerToRawData) + within;
    }
    throw std::runtime_error("fixture RVA is outside every section");
}

std::string string_at_rva(const std::vector<uint8_t>& bytes, uint32_t rva) {
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(bytes.data());
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    const auto* sec = IMAGE_FIRST_SECTION(nt);
    for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; ++i, ++sec) {
        const uint64_t span = sec->Misc.VirtualSize ? sec->Misc.VirtualSize : sec->SizeOfRawData;
        if (rva < sec->VirtualAddress || rva - sec->VirtualAddress >= span) continue;
        size_t offset = raw_offset_for_rva(bytes, rva, 1);
        const size_t end = static_cast<size_t>(sec->PointerToRawData) + sec->SizeOfRawData;
        const size_t begin = offset;
        while (offset < end && bytes[offset]) ++offset;
        if (offset == end) throw std::runtime_error("fixture string is not terminated");
        return std::string(reinterpret_cast<const char*>(bytes.data() + begin), offset - begin);
    }
    throw std::runtime_error("fixture string RVA is outside every section");
}

void replace_string_at_rva(std::vector<uint8_t>& bytes, uint32_t rva, const std::string& replacement) {
    const std::string old = string_at_rva(bytes, rva);
    if (replacement.size() > old.size()) throw std::runtime_error("fixture replacement string is too long");
    const size_t offset = raw_offset_for_rva(bytes, rva, old.size() + 1);
    std::memset(bytes.data() + offset, 0, old.size() + 1);
    std::memcpy(bytes.data() + offset, replacement.data(), replacement.size());
}

// Produces a synthetic A -> B -> A import graph from the ordinary fixture. TLS is removed so both copies can be live,
// and one long KERNEL32 import name is retargeted to the other copy's tiny_tls_plain export. Optionally corrupting A's
// first unwind entry fails only after B has finished mapping and binding its import back to the already-published A.
fs::path copy_cycle_fixture(const fs::path& source, const fs::path& destination, const fs::path& dependency,
                            bool corrupt_unwind) {
    static_assert(sizeof("kernel32.dll") == sizeof("cycle_aa.dll"));
    static_assert(sizeof("kernel32.dll") == sizeof("cycle_bb.dll"));
    std::vector<uint8_t> bytes = read_file(source);
    auto* dos = reinterpret_cast<IMAGE_DOS_HEADER*>(bytes.data());
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS64*>(bytes.data() + dos->e_lfanew);
    nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_TLS] = {};

    bool patched_import = false;
    auto& imports = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!imports.Size) throw std::runtime_error("cycle fixture has no import table");
    for (uint64_t i = 0;; ++i) {
        const uint64_t rva = imports.VirtualAddress + i * sizeof(IMAGE_IMPORT_DESCRIPTOR);
        const size_t descriptor_offset = raw_offset_for_rva(bytes, static_cast<uint32_t>(rva),
                                                            sizeof(IMAGE_IMPORT_DESCRIPTOR));
        auto* descriptor = reinterpret_cast<IMAGE_IMPORT_DESCRIPTOR*>(bytes.data() + descriptor_offset);
        if (!descriptor->Name) break;
        if (rt::lower(string_at_rva(bytes, descriptor->Name)) != "kernel32.dll") continue;
        const uint32_t lookup = descriptor->OriginalFirstThunk ? descriptor->OriginalFirstThunk : descriptor->FirstThunk;
        for (uint64_t slot = 0;; ++slot) {
            const uint64_t thunk_rva = uint64_t(lookup) + slot * sizeof(IMAGE_THUNK_DATA64);
            const size_t thunk_offset = raw_offset_for_rva(bytes, static_cast<uint32_t>(thunk_rva),
                                                            sizeof(IMAGE_THUNK_DATA64));
            const auto thunk = *reinterpret_cast<const IMAGE_THUNK_DATA64*>(bytes.data() + thunk_offset);
            if (!thunk.u1.AddressOfData) break;
            if (IMAGE_SNAP_BY_ORDINAL64(thunk.u1.Ordinal)) continue;
            const uint32_t name_rva = static_cast<uint32_t>(thunk.u1.AddressOfData);
            if (string_at_rva(bytes, name_rva + sizeof(uint16_t)) != "GetEnvironmentVariableW") continue;
            replace_string_at_rva(bytes, name_rva + sizeof(uint16_t), "tiny_tls_plain");
            replace_string_at_rva(bytes, descriptor->Name, dependency.filename().string());
            patched_import = true;
            break;
        }
    }
    if (!patched_import) throw std::runtime_error("cycle fixture import was not found");

    if (corrupt_unwind) {
        auto& unwind = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXCEPTION];
        if (unwind.Size < sizeof(IMAGE_RUNTIME_FUNCTION_ENTRY))
            throw std::runtime_error("cycle fixture has no unwind entry to corrupt");
        const size_t offset = raw_offset_for_rva(bytes, unwind.VirtualAddress, sizeof(IMAGE_RUNTIME_FUNCTION_ENTRY));
        auto* entry = reinterpret_cast<IMAGE_RUNTIME_FUNCTION_ENTRY*>(bytes.data() + offset);
        entry->UnwindData = nt->OptionalHeader.SizeOfImage;
    }
    write_file(destination, bytes.data(), bytes.size());
    return destination;
}

void test_tls(const fs::path& dll) {
    std::printf("\n-- static TLS: %s --\n", dll.string().c_str());
    uint32_t index = rt::kNoTlsIndex;
    void* block = nullptr;
    void* saved = nullptr;
    {
        rt::Loader loader(dll.parent_path());
        rt::Module& m = loader.load(dll);

        const auto* tls = mapped_tls(m);
        check(tls != nullptr, "the mapped fixture has a TLS directory");
        check(m.tls_index != rt::kNoTlsIndex, "load() assigns the reserved module TLS index");
        check(m.tls_block != nullptr && m.tls_block_size >= sizeof(int), "load() installs a TLS template block");
        if (tls) {
            check(tls->AddressOfIndex != 0, "AddressOfIndex is non-null");
            if (tls->AddressOfIndex) {
                const auto stored = *reinterpret_cast<const DWORD*>(static_cast<uintptr_t>(tls->AddressOfIndex));
                check(stored == m.tls_index, "AddressOfIndex holds the module TLS index");
            }
            check(tls->AddressOfCallBacks != 0, "AddressOfCallBacks is non-null");
            const uint64_t template_size =
                tls->EndAddressOfRawData - tls->StartAddressOfRawData + tls->SizeOfZeroFill;
            check(m.tls_block_size == template_size, "the allocated block covers the template and zero-fill");
        }
        std::printf("     tls_index=%lu block=%p size=%u\n", static_cast<unsigned long>(m.tls_index), m.tls_block,
                    m.tls_block_size);
        check(m.tls_saved_block != nullptr && m.tls_saved_block != m.tls_block,
              "the loader saved the helper DLL's block before replacing it");
        check(module_tls_slots()[m.tls_index] == m.tls_block,
              "the module TLS array (gs:[58h]) points at the template copy");

        const auto get = find_export<int(__cdecl*)()>(m, "tiny_tls_get");
        const auto set = find_export<void(__cdecl*)(int)>(m, "tiny_tls_set");
        const auto callback_count = find_export<int(__cdecl*)()>(m, "tiny_tls_callback_count");
        const auto attach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_attach_count");
        const auto detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_detach_count");
        const auto thread_attach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_attach_count");
        const auto thread_detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_detach_count");
        const auto thread_detach_tls_value = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_detach_tls_value");
        const auto last_reason = find_export<DWORD(__cdecl*)()>(m, "tiny_tls_last_reason");
        const auto callback_base = find_export<PVOID(__cdecl*)()>(m, "tiny_tls_callback_base");
        const auto callback_reserved = find_export<PVOID(__cdecl*)()>(m, "tiny_tls_callback_reserved");
        const auto dllmain_count = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_count");

        check(get() == 7, "__declspec(thread) reads the template value 7");
        set(42);
        check(get() == 42, "the per-thread copy is writable");

        check(callback_count() == 0, "load() does not run TLS callbacks");
        check(dllmain_count() == 0, "load() does not run DllMain");

        loader.initialise();
        check(callback_count() == 1, "initialise() calls the process TLS callback once");
        check(attach_count() == 1 && last_reason() == DLL_PROCESS_ATTACH,
              "the callback receives DLL_PROCESS_ATTACH");
        check(callback_base() == m.base, "the callback receives the mapped image base");
        check(callback_reserved() == nullptr, "process attach receives nullptr as the reserved argument");
        check(dllmain_count() == 1, "initialise() calls DllMain(DLL_PROCESS_ATTACH) once");

        // No test-side install/uninstall: the production dispatcher must give this thread its own template and run
        // both the fixture's TLS callback and DllMain thread notices.
        int worker_before = -1;
        int worker_after = -1;
        void* worker_block = nullptr;
        std::thread worker([&] {
            worker_block = module_tls_slots()[m.tls_index];
            worker_before = get();
            set(99);
            worker_after = get();
        });
        worker.join();
        check(worker_block != nullptr && worker_block != m.tls_block,
              "the dispatcher installs a distinct TLS block on a new thread");
        check(worker_before == 7, "the new thread sees the template value 7, not the main thread's 42");
        check(worker_after == 99, "the new thread's write is confined to its own block");
        check(get() == 42, "the main thread's TLS value is unchanged after the worker exit");
        check(callback_count() == 3 && thread_attach_count() == 1 && thread_detach_count() == 1,
              "the dispatcher delivers one thread attach and detach to the TLS callback");
        check(dllmain_count() == 3, "the dispatcher delivers both thread notices to DllMain");
        MEMORY_BASIC_INFORMATION worker_info{};
        check(worker_block && (VirtualQuery(worker_block, &worker_info, sizeof(worker_info)) == 0 ||
                               worker_info.State == MEM_FREE),
              "the dispatcher frees the worker TLS block after detach");

        const uint32_t first_index = m.tls_index;
        rt::Module& again = loader.load(dll);
        check(&again == &m, "load(dll) twice returns the same Module");
        check(again.tls_index == first_index && loader.modules().size() == 1,
              "duplicate load does not install a second TLS index");

        const auto entry = find_export<DWORD(WINAPI*)(void*)>(m, "tiny_tls_entry");
        const auto entry_block = find_export<PVOID(__cdecl*)()>(m, "tiny_tls_entry_block");
        const auto probe_worker_block = find_export<PVOID(__cdecl*)()>(m, "tiny_tls_worker_block");
        const int entry_code = rt::process::run_entry(loader, m, reinterpret_cast<void*>(entry));
        check(entry_code == 0, "run_entry uses automatic TLS for the entry thread and its worker");
        std::printf("     entry callbacks=%d thread_attach=%d thread_detach=%d\n", callback_count(),
                    thread_attach_count(), thread_detach_count());
        check(callback_count() == 7 && thread_attach_count() == 3 && thread_detach_count() == 3,
              "run_entry and its worker each receive one thread attach and detach");
        check(dllmain_count() == 7, "DllMain receives every process and thread notice exactly once");
        check(attach_count() == 1 && detach_count() == 0,
              "run_entry does not repeat process attach or deliver process detach early");
        check(last_reason() == DLL_THREAD_DETACH, "the entry thread detaches before it exits");
        check(thread_detach_tls_value() == 31415,
              "DLL_THREAD_DETACH reads the entry thread's TLS before it is removed");
        MEMORY_BASIC_INFORMATION entry_info{};
        check(entry_block() != nullptr &&
                  (VirtualQuery(entry_block(), &entry_info, sizeof(entry_info)) == 0 ||
                   entry_info.State == MEM_FREE),
              "run_entry frees the entry thread's TLS block");
        MEMORY_BASIC_INFORMATION probe_worker_info{};
        check(probe_worker_block() &&
                  (VirtualQuery(probe_worker_block(), &probe_worker_info, sizeof(probe_worker_info)) == 0 ||
                   probe_worker_info.State == MEM_FREE),
              "the entry-created worker's TLS block is freed automatically");
        check(get() == 42, "the entry thread's TLS writes do not change the loading thread");
        check(module_tls_slots()[m.tls_index] == m.tls_block,
              "the loading thread keeps its own TLS block after run_entry returns");

        check(loader.shutdown(), "shutdown succeeds after every notified game thread has detached");
        check(callback_count() == 8 && detach_count() == 1 && last_reason() == DLL_PROCESS_DETACH,
              "shutdown delivers one DLL_PROCESS_DETACH TLS callback");
        check(callback_reserved() == nullptr,
              "orderly process detach receives nullptr as the reserved argument");
        check(dllmain_count() == 8, "shutdown delivers DllMain(DLL_PROCESS_DETACH) once");
        check(!m.initialised, "shutdown marks the module detached");
        check(loader.shutdown(), "shutdown is idempotent");
        check(callback_count() == 8 && dllmain_count() == 8, "idempotent shutdown does not repeat detach");

        index = m.tls_index;
        block = m.tls_block;
        saved = m.tls_saved_block;
    }
    check(module_tls_slots()[index] == saved,
          "~Loader restores the helper DLL's block in the current thread");
    MEMORY_BASIC_INFORMATION info{};
    check(VirtualQuery(block, &info, sizeof(info)) == 0 || info.State == MEM_FREE, "~Loader frees the TLS block");
}

void test_second_tls_module_rejected(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- one mapped TLS module at a time --\n");
    const fs::path copy = temp / "tiny_tls_second.dll";
    std::error_code ec;
    fs::copy_file(dll, copy, fs::copy_options::overwrite_existing, ec);
    check(!ec, "copied the TLS fixture under a second name");

    {
        rt::Loader loader(dll.parent_path());
        rt::Module& first = loader.load(dll);
        check(first.tls_index != rt::kNoTlsIndex, "the first TLS module is initialized");

        bool rejected = false;
        std::string message;
        try {
            loader.load(copy);
        } catch (const std::runtime_error& e) {
            rejected = true;
            message = e.what();
        }
        check(rejected, "a second mapped module with TLS is rejected instead of sharing a slot");
        check(message.find("only one manually mapped module") != std::string::npos,
              "the rejection explains the one-module TLS limit");
    }

    // After the first loader restores its slot, the copy loads normally.
    {
        rt::Loader loader(copy.parent_path());
        rt::Module& m = loader.load(copy);
        check(m.tls_index != rt::kNoTlsIndex, "the copied TLS module loads after the first loader is destroyed");
        check(find_export<int(__cdecl*)()>(m, "tiny_tls_get")() == 7, "the copied module reads its template value");
    }
}

void test_failed_load_is_retryable(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- failed mapping rolls back its module and TLS slot --\n");
    const fs::path broken = copy_with_invalid_exports(dll, temp / "tiny_tls_bad_exports.dll");
    rt::Loader loader(dll.parent_path());
    for (int attempt = 0; attempt < 2; ++attempt) {
        bool rejected = false;
        try {
            loader.load(broken);
        } catch (const std::runtime_error& e) {
            rejected = std::strstr(e.what(), "export directory") != nullptr;
        }
        check(rejected, "each load rejects the corrupt export directory instead of returning a cached partial module");
        check(loader.modules().empty(), "the failed attempt leaves no module in the mapping list");
        check(loader.tls_module() == nullptr, "the failed attempt releases the manually mapped TLS slot");
    }
    rt::Module& good = loader.load(dll);
    check(good.tls_index != rt::kNoTlsIndex && good.base != nullptr,
          "a valid TLS module loads after two rolled-back failures");
}

void test_recursive_failure_rolls_back_graph(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- recursive load failure rolls back the whole graph --\n");
    const fs::path dependency = temp / "cycle_bb.dll";
    const fs::path broken = copy_cycle_fixture(dll, temp / "cycle_aa.dll", dependency, true);
    copy_cycle_fixture(dll, dependency, broken, false);
    rt::Loader loader(temp);
    for (int attempt = 0; attempt < 2; ++attempt) {
        bool rejected = false;
        try {
            loader.load(broken);
        } catch (const std::runtime_error& e) {
            rejected = std::strstr(e.what(), "unwind entry") != nullptr;
        }
        check(rejected, "the outer cycle fixture fails after its dependency has bound");
        check(loader.modules().empty(), "a failed cycle leaves neither the importer nor its dependency cached");
        check(loader.initialisation_order().empty(), "a failed cycle leaves no dependency in the attach order");
    }

    const fs::path good = copy_cycle_fixture(dll, temp / "cycle_aa.dll", dependency, false);
    loader.load(good);
    check(loader.modules().size() == 2, "a valid A -> B -> A graph maps both modules exactly once");
    check(loader.initialisation_order().size() == 2, "both modules enter the dependency-first attach order");
    for (const auto* module : loader.modules()) {
        const auto& imports = module->imports;
        check(std::any_of(imports.begin(), imports.end(), [](const rt::ImportRecord& record) {
                  return record.dll == "cycle_aa.dll" || record.dll == "cycle_bb.dll";
              }) && std::any_of(imports.begin(), imports.end(), [](const rt::ImportRecord& record) {
                  return record.name == "tiny_tls_plain" && record.binding == rt::Binding::Module;
              }),
              "the cyclic import is bound to the other mapped module");
    }
}

void test_lifecycle_thread_affinity_and_late_load(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- lifecycle thread affinity and immutable post-attach graph --\n");
    const fs::path image = copy_without_directory(dll, temp / "tiny_affinity.dll", IMAGE_DIRECTORY_ENTRY_TLS);
    rt::Loader loader(temp);
    rt::Module& module = loader.load(image);

    bool init_rejected = false;
    std::thread wrong_init([&] {
        try {
            loader.initialise();
        } catch (const std::runtime_error& e) {
            init_rejected = std::strstr(e.what(), "constructing thread") != nullptr;
        }
    });
    wrong_init.join();
    check(init_rejected, "initialise() rejects a thread other than the Loader's constructing thread");
    check(!module.initialised && !loader.thread_notifications_enabled(),
          "rejected initialise() runs no callback and claims no listener");

    loader.initialise();
    bool shutdown_rejected = false;
    std::thread wrong_shutdown([&] { shutdown_rejected = !loader.shutdown(); });
    wrong_shutdown.join();
    check(shutdown_rejected, "shutdown() refuses to detach on a different thread");
    check(module.initialised && loader.thread_notifications_enabled(),
          "wrong-thread shutdown leaves the initialized graph and listener intact");
    check(&loader.load(image) == &module, "a cache hit remains valid after initialisation begins");

    const fs::path late = copy_without_directory(dll, temp / "tiny_late.dll", IMAGE_DIRECTORY_ENTRY_TLS);
    bool late_rejected = false;
    try {
        loader.load(late);
    } catch (const std::runtime_error& e) {
        late_rejected = std::strstr(e.what(), "after initialisation has begun") != nullptr;
    }
    check(late_rejected, "an uncached load is rejected after thread-notification dispatch begins");
    check(loader.modules().size() == 1, "the rejected late load does not mutate the notification graph");
    check(loader.shutdown(), "the constructing thread can still shut down normally");

    bool cached_after_shutdown_rejected = false;
    try {
        loader.load(image);
    } catch (const std::runtime_error& e) {
        cached_after_shutdown_rejected = std::strstr(e.what(), "after shutdown") != nullptr;
    }
    check(cached_after_shutdown_rejected, "even a cache hit is rejected after shutdown completes");
}

void test_tls_template_requires_index(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- nonempty TLS template requires AddressOfIndex --\n");
    const fs::path broken = copy_without_tls_index(dll, temp / "tiny_tls_no_index.dll");
    rt::Loader loader(dll.parent_path());
    bool rejected = false;
    try {
        loader.load(broken);
    } catch (const std::runtime_error& e) {
        rejected = std::strstr(e.what(), "no AddressOfIndex") != nullptr;
    }
    check(rejected, "a nonempty TLS template without an index field is rejected");
    check(loader.modules().empty(), "the malformed TLS image is absent from the module list");
}

void test_listener_singleton(const fs::path& dll) {
    std::printf("\n-- one process-wide listener owner --\n");
    rt::Loader owner(dll.parent_path());
    owner.load(dll);
    owner.initialise();
    check(owner.thread_notifications_enabled(), "the first Loader owns thread notifications");

    {
        rt::Loader contender(dll.parent_path());
        bool rejected = false;
        try {
            contender.initialise();
        } catch (const std::runtime_error& e) {
            rejected = std::strstr(e.what(), "already owns process-wide thread notifications") != nullptr;
        }
        check(rejected, "a second Loader cannot replace the active listener");
        check(!contender.thread_notifications_enabled(), "the rejected Loader does not claim notification ownership");
    }
    check(owner.thread_notifications_enabled(), "destroying the contender leaves the original listener installed");
    check(owner.shutdown(), "the original owner can still shut down and release the listener");
}

void test_thread_created_during_process_attach(const fs::path& dll) {
    std::printf("\n-- thread created during DLL_PROCESS_ATTACH --\n");
    check(SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_THREAD", L"1") != 0,
          "the fixture is asked to create a worker from DllMain");
    rt::Loader loader(dll.parent_path());
    rt::Module& m = loader.load(dll);
    loader.initialise();
    SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_THREAD", nullptr);

    const auto wait_worker = find_export<int(__cdecl*)()>(m, "tiny_tls_wait_dllmain_worker");
    const auto worker_tls = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_worker_tls_value");
    const auto thread_attach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_attach_count");
    const auto thread_detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_detach_count");
    const auto dllmain_count = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_count");
    check(wait_worker() == 0, "the DllMain-created worker completes after process attach finishes");
    check(worker_tls() == 7, "the early worker receives an independent initialized TLS block");
    check(thread_attach_count() == 1 && thread_detach_count() == 1,
          "the early worker receives exactly one pair of thread notifications");
    check(dllmain_count() == 3, "the early worker receives process attach followed by both thread notices");
    check(loader.thread_notification_errors() == 0, "the attach sequence records no notification errors");
    check(loader.shutdown(), "shutdown succeeds after the early worker detaches");
}

void wait_for_blocking_worker(const std::function<int()>& entered);

void test_failed_process_attach_is_terminal(const fs::path& dll) {
    std::printf("\n-- failed process attach is terminal and balanced --\n");
    for (const wchar_t* result : {L"false", L"throw"}) {
        check(SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_RESULT", result) != 0,
              "the fixture is asked to fail DLL_PROCESS_ATTACH");
        check(SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_THREAD", L"1") != 0,
              "the failing DllMain creates a worker before failing");
        rt::Loader loader(dll.parent_path());
        rt::Module& m = loader.load(dll);
        bool rejected = false;
        try {
            loader.initialise();
        } catch (const std::exception& e) {
            rejected = e.what()[0] != '\0';
        }
        SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_RESULT", nullptr);
        SetEnvironmentVariableW(L"LEONIDA_TLS_DLLMAIN_THREAD", nullptr);
        check(rejected, "a FALSE or throwing DllMain makes initialise() fail");
        check(!m.initialised, "a failed process attach is never published to thread dispatch");

        const auto wait_worker = find_export<int(__cdecl*)()>(m, "tiny_tls_wait_dllmain_worker");
        const auto callback_count = find_export<int(__cdecl*)()>(m, "tiny_tls_callback_count");
        const auto attach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_attach_count");
        const auto detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_detach_count");
        const auto thread_attach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_attach_count");
        const auto thread_detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_thread_detach_count");
        const auto dllmain_count = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_count");
        const auto dllmain_process_attach = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_process_attach");
        const auto dllmain_process_detach = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_process_detach");
        const auto dllmain_thread_attach = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_thread_attach");
        const auto dllmain_thread_detach = find_export<int(__cdecl*)()>(m, "tiny_tls_dllmain_thread_detach");
        const auto dllmain_caller = find_export<PVOID(__cdecl*)()>(m, "tiny_tls_dllmain_caller");
        const auto dllmain_thread = find_export<DWORD(__cdecl*)()>(m, "tiny_tls_dllmain_thread");
        check(wait_worker() == 0, "the worker created by the failing DllMain exits");
        std::printf("     result=%ls callback=%d attach=%d detach=%d thread_attach=%d thread_detach=%d dllmain=%d(%d/%d/%d/%d)\n",
                    result, callback_count(), attach_count(), detach_count(), thread_attach_count(),
                    thread_detach_count(), dllmain_count(), dllmain_process_attach(), dllmain_process_detach(),
                    dllmain_thread_attach(), dllmain_thread_detach());
        std::printf("     last DllMain caller=%p thread=%lu loading_thread=%lu\n", dllmain_caller(),
                    static_cast<unsigned long>(dllmain_thread()), static_cast<unsigned long>(GetCurrentThreadId()));
        const int expected_dllmain_calls = std::wcscmp(result, L"false") == 0 ? 2 : 1;
        check(thread_attach_count() == 0 && thread_detach_count() == 0,
              "the worker receives no thread notices for a module whose process attach failed");
        check(dllmain_count() == expected_dllmain_calls,
              "the failed module receives no DllMain thread attach or detach");
        check(attach_count() == 1 && detach_count() == 1 && callback_count() == 2,
              "TLS process attach is balanced by TLS process detach after the failure");
        check(loader.thread_notifications_enabled(), "the listener remains installed while the failed attach's worker exists");

        bool retry_rejected = false;
        try {
            loader.initialise();
        } catch (const std::runtime_error& e) {
            retry_rejected = std::strstr(e.what(), "cannot retry") != nullptr;
        }
        check(retry_rejected, "initialise() cannot replay a partially completed process attach");
        check(callback_count() == 2 && dllmain_count() == expected_dllmain_calls,
              "the rejected retry runs no image callback");
        check(loader.shutdown(), "shutdown can retire a terminally failed initialisation after its worker exits");
        check(!loader.thread_notifications_enabled(), "successful shutdown releases the listener after a failed attach");
    }
}

void test_thread_attach_failure_continues_and_balances(const fs::path& dll, const fs::path& temp) {
    std::printf("\n-- thread attach failure continues and balances later modules --\n");
    const fs::path plain = copy_without_directory(dll, temp / "tiny_thread_failure_plain.dll",
                                                  IMAGE_DIRECTORY_ENTRY_TLS);
    rt::Loader loader(temp);
    rt::Module& first = loader.load(dll);
    rt::Module& second = loader.load(plain);
    loader.initialise();
    const auto first_dllmain = find_export<int(__cdecl*)()>(first, "tiny_tls_dllmain_count");
    const auto second_dllmain = find_export<int(__cdecl*)()>(second, "tiny_tls_dllmain_count");
    const auto thread_attach = find_export<int(__cdecl*)()>(first, "tiny_tls_thread_attach_count");
    const auto thread_detach = find_export<int(__cdecl*)()>(first, "tiny_tls_thread_detach_count");

    check(SetEnvironmentVariableW(L"LEONIDA_TLS_THREAD_ATTACH_THROW", L"1") != 0,
          "the first module's TLS thread-attach callback is asked to throw");
    std::thread worker([] {});
    worker.join();
    SetEnvironmentVariableW(L"LEONIDA_TLS_THREAD_ATTACH_THROW", nullptr);

    check(thread_attach() == 1 && thread_detach() == 1,
          "the throwing TLS attach is rolled back with its matching TLS detach");
    check(first_dllmain() == 1, "a module whose TLS attach failed receives no DllMain thread notice");
    check(second_dllmain() == 3, "the next module still receives process attach, thread attach and thread detach");
    check(loader.thread_notification_errors() == 1, "the callback failure is reported exactly once");
    check(loader.shutdown(), "shutdown succeeds after the failed worker notification has drained");
}

void test_shutdown_tracks_thread_created_during_detach(const fs::path& dll) {
    std::printf("\n-- shutdown tracks a thread created during DLL_PROCESS_DETACH --\n");
    check(SetEnvironmentVariableW(L"LEONIDA_TLS_PROCESS_DETACH_THREAD", L"1") != 0,
          "the fixture is asked to create a persistent worker during process detach");
    rt::Loader loader(dll.parent_path());
    rt::Module& m = loader.load(dll);
    loader.initialise();
    const auto entered = find_export<int(__cdecl*)()>(m, "tiny_tls_detach_worker_entered");
    const auto stop = find_export<int(__cdecl*)()>(m, "tiny_tls_stop_detach_worker");
    const auto detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_detach_count");

    const bool detached = loader.shutdown();
    SetEnvironmentVariableW(L"LEONIDA_TLS_PROCESS_DETACH_THREAD", nullptr);
    wait_for_blocking_worker(entered);
    check(entered() != 0, "the process-detach worker reaches mapped code");
    check(!detached, "shutdown refuses completion while the detach-created worker is alive");
    check(loader.thread_notifications_enabled(), "the listener is restored so that worker can later detach");
    check(stop() == 0, "the detach-created worker exits and its TLS detach completes");
    check(loader.shutdown(), "a retry succeeds after the detach-created worker exits");
    check(detach_count() == 1, "the retry does not repeat DLL_PROCESS_DETACH");
    check(!loader.thread_notifications_enabled(), "the final shutdown releases the listener");
}

void wait_for_blocking_worker(const std::function<int()>& entered) {
    for (int i = 0; i < 5000; ++i) {
        if (entered()) return;
        Sleep(1);
    }
}

void test_shutdown_retry(const fs::path& dll) {
    std::printf("\n-- shutdown retries after a worker exits --\n");
    rt::Loader loader(dll.parent_path());
    rt::Module& m = loader.load(dll);
    loader.initialise();
    const auto start = find_export<int(__cdecl*)()>(m, "tiny_tls_start_blocking_worker");
    const auto entered = find_export<int(__cdecl*)()>(m, "tiny_tls_blocking_worker_entered");
    const auto stop = find_export<int(__cdecl*)()>(m, "tiny_tls_stop_blocking_worker");
    const auto detach_count = find_export<int(__cdecl*)()>(m, "tiny_tls_detach_count");

    check(start() == 0, "the mapped fixture starts a persistent worker");
    wait_for_blocking_worker(entered);
    check(entered() != 0, "the worker reached its start routine with mapped TLS installed");
    check(!loader.shutdown(), "shutdown refuses process detach while the worker is alive");
    check(stop() == 0, "the worker exits and its thread handle proves TLS detach completed");
    check(loader.shutdown(), "a later shutdown succeeds after the worker has drained");
    check(detach_count() == 1, "the retry delivers exactly one process detach");
}

void destructor_worker_child(const fs::path& dll) {
    rt::Loader loader(dll.parent_path());
    rt::Module& m = loader.load(dll);
    loader.initialise();
    const auto start = find_export<int(__cdecl*)()>(m, "tiny_tls_start_blocking_worker");
    const auto entered = find_export<int(__cdecl*)()>(m, "tiny_tls_blocking_worker_entered");
    check(start() == 0, "the fatal-path fixture starts its persistent worker");
    wait_for_blocking_worker(entered);
    check(entered() != 0, "the worker is executing mapped code before destruction");
    check(!loader.shutdown(), "shutdown reports that quiescence is not proven");
    // The process-fatal destructor must terminate with rt::kLoaderFatalExitCode here.
}

struct DestructorContext {
    rt::Loader* loader;
    HANDLE release;
};

unsigned __stdcall destroy_on_other_thread(void* context) {
    auto* state = static_cast<DestructorContext*>(context);
    WaitForSingleObject(state->release, INFINITE);
    delete state->loader;
    return 0;
}

void cross_thread_destructor_child(const fs::path& dll) {
    auto* loader = new rt::Loader(dll.parent_path());
    loader->load(dll);
    DestructorContext context{loader, CreateEventW(nullptr, TRUE, FALSE, nullptr)};
    if (!context.release) throw std::runtime_error("cannot create destructor release event");
    // This thread exists before the listener is installed, so it has no active game-thread notification. Releasing
    // it only after initialise() isolates the constructing-thread affinity check from the live-worker fatal path.
    const uintptr_t thread = _beginthreadex(nullptr, 0, destroy_on_other_thread, &context, 0, nullptr);
    if (!thread) throw std::runtime_error("cannot create destructor thread");
    loader->initialise();
    SetEvent(context.release);
    WaitForSingleObject(reinterpret_cast<HANDLE>(thread), INFINITE);
    CloseHandle(reinterpret_cast<HANDLE>(thread));
    CloseHandle(context.release);
    std::fprintf(stderr, "loader_tls_test: cross-thread destruction unexpectedly returned\n");
}

void print_result() {
    if (g_failures == 0)
        std::printf("\nloader_tls_test: OK (%d checks)\n", g_checks);
    else
        std::printf("\nloader_tls_test: FAILED (%d checks, %d failure%s)\n", g_checks, g_failures,
                    g_failures == 1 ? "" : "s");
}

}  // namespace

int main(int argc, char** argv) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    std::printf("loader_tls_test: static TLS against locally built fixtures\n");
    if (argc != 2 && !(argc == 3 && (std::strcmp(argv[1], "--destructor-worker-child") == 0 ||
                                    std::strcmp(argv[1], "--cross-thread-destructor-child") == 0))) {
        std::fprintf(stderr,
                     "usage: loader_tls_test <tiny_tls.dll> | loader_tls_test <child mode> <tiny_tls.dll>\n");
        return 2;
    }
    const fs::path tls_dll = argv[argc - 1];

    try {
        check(fs::exists(tls_dll), "tiny_tls fixture exists");
        if (!fs::exists(tls_dll)) {
            print_result();
            return 1;
        }

        if (argc == 3) {
            if (std::strcmp(argv[1], "--destructor-worker-child") == 0)
                destructor_worker_child(tls_dll);
            else
                cross_thread_destructor_child(tls_dll);
        } else {
            TempDir temp;
            test_tls(tls_dll);
            test_failed_load_is_retryable(tls_dll, temp.path);
            test_recursive_failure_rolls_back_graph(tls_dll, temp.path);
            test_lifecycle_thread_affinity_and_late_load(tls_dll, temp.path);
            test_tls_template_requires_index(tls_dll, temp.path);
            test_second_tls_module_rejected(tls_dll, temp.path);
            test_listener_singleton(tls_dll);
            test_thread_created_during_process_attach(tls_dll);
            test_failed_process_attach_is_terminal(tls_dll);
            test_thread_attach_failure_continues_and_balances(tls_dll, temp.path);
            test_shutdown_tracks_thread_created_during_detach(tls_dll);
            test_shutdown_retry(tls_dll);
        }
    } catch (const std::exception& e) {
        ++g_checks;
        ++g_failures;
        std::printf("FAIL unexpected exception: %s\n", e.what());
    }

    print_result();
    return g_failures ? 1 : 0;
}
