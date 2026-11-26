#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <commctrl.h>
#include <commdlg.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <limits>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <string>
#include <unordered_map>
#include <vector>

namespace fs = std::filesystem;

namespace {

constexpr wchar_t kGameExe[] = L"game_scarlett_master.exe";

void show_error(const wchar_t* message) {
    MessageBoxW(nullptr, message, L"Lanceur du jeu", MB_OK | MB_ICONERROR);
}

void show_info(const wchar_t* message) {
    MessageBoxW(nullptr, message, L"GTA VI", MB_OK | MB_ICONINFORMATION);
}

fs::path launcher_directory() {
    std::vector<wchar_t> buffer(32768);
    const DWORD length = GetModuleFileNameW(nullptr, buffer.data(), static_cast<DWORD>(buffer.size()));
    if (length == 0 || length >= buffer.size()) {
        show_error(L"Impossible de déterminer le dossier du lanceur.");
        return {};
    }
    return fs::path(std::wstring(buffer.data(), length)).parent_path();
}

fs::path environment_path(const wchar_t* name) {
    DWORD needed = GetEnvironmentVariableW(name, nullptr, 0);
    if (needed == 0) return {};
    std::vector<wchar_t> buffer(needed);
    const DWORD copied = GetEnvironmentVariableW(name, buffer.data(), needed);
    if (copied == 0 || copied >= needed) return {};
    return fs::path(std::wstring(buffer.data(), copied));
}

void set_default_environment(const wchar_t* name, const fs::path& value) {
    if (GetEnvironmentVariableW(name, nullptr, 0) != 0) return;
    SetEnvironmentVariableW(name, value.c_str());
}

// Settings shared by play and shader warm-up. The cache is keyed by them, so
// both paths must set the same values. Nothing overrides a user's variable.
void set_game_environment(const fs::path& launcher_dir) {
    set_default_environment(L"GTA6_CACHE_DIR", launcher_dir / L"cache");
    set_default_environment(L"GTA6_DATA_DIR", launcher_dir / L"saves");
    if (const fs::path config = launcher_dir / L"cfg" / L"GTA6.toml";
        fs::is_regular_file(config)) {
        set_default_environment(L"GTA6_CONFIG", config);
    }
    set_default_environment(L"GTA6_LOG", L"info,gta6_graphics::descriptor::host=error");
    // The performance defaults (texture guard, pool asserts, copy-path
    // switches) live in the engine itself now, so the desktop shortcut that
    // starts GTA6.exe directly gets exactly the same values. They are applied
    // at the top of the engine's main, before any other thread exists.
}

std::wstring quote(const fs::path& path);

// Pre-translate every shader and pre-build its compute pipeline with exactly
// the settings the next play will use, in a visible progress console.
void start_warm(const fs::path& launcher_dir, const fs::path& game_exe) {
    const fs::path engine = launcher_dir / L"GTA6.exe";
    if (!fs::is_regular_file(engine)) {
        show_error(L"GTA6.exe est introuvable à côté de Launcher.exe.");
        return;
    }
    set_game_environment(launcher_dir);
    std::wstring command = quote(engine) + L" warm";
    const fs::path shaders = game_exe.parent_path() / L"shaders.rpf";
    if (fs::is_regular_file(shaders)) command += L" " + quote(shaders);
    command += L" " + quote(game_exe);
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    if (!CreateProcessW(engine.c_str(), command.data(), nullptr, nullptr, FALSE,
                        CREATE_NEW_CONSOLE, nullptr, launcher_dir.c_str(), &startup, &process)) {
        show_error((L"Impossible de démarrer le préchauffage (erreur Windows " +
                    std::to_wstring(GetLastError()) + L").").c_str());
        return;
    }
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
}

// Optional append-only record consumed by Profile. It closes the observability
// gap left by process ancestry when Engine relaunches itself after its parent
// has exited. A requested journal is a correctness gate: write failure makes
// the run fail and the Job Object is closed.
class SupervisionJournal {
public:
    SupervisionJournal() {
        const DWORD needed = GetEnvironmentVariableW(L"GTA6_SUPERVISION_JOURNAL", nullptr, 0);
        if (needed == 0) {
            enabled_ = GetLastError() != ERROR_ENVVAR_NOT_FOUND;
            if (enabled_) fail(L"the variable is present but empty");
            return;
        }
        std::vector<wchar_t> buffer(needed);
        const DWORD copied = GetEnvironmentVariableW(L"GTA6_SUPERVISION_JOURNAL", buffer.data(), needed);
        if (copied == 0 || copied >= needed) {
            enabled_ = true;
            fail(L"the path could not be read");
            return;
        }
        enabled_ = true;
        path_ = fs::path(std::wstring(buffer.data(), copied));
        handle_ = CreateFileW(path_.c_str(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                              nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (handle_ == INVALID_HANDLE_VALUE) {
            handle_ = nullptr;
            fail(L"the file could not be opened");
        }
    }

    ~SupervisionJournal() {
        if (handle_) CloseHandle(handle_);
    }

    SupervisionJournal(const SupervisionJournal&) = delete;
    SupervisionJournal& operator=(const SupervisionJournal&) = delete;

    bool healthy() const { return !enabled_ || !failed_; }

    bool start(HANDLE process, DWORD pid) {
        wchar_t image[32768]{};
        DWORD size = static_cast<DWORD>(std::size(image));
        if (!QueryFullProcessImageNameW(process, 0, image, &size)) {
            fail(L"the process image could not be identified");
            return false;
        }
        return write(L"start\t" + std::to_wstring(unix_milliseconds()) + L"\t" +
                     std::to_wstring(pid) + L"\t" + std::wstring(image, size) + L"\n");
    }

    bool exit(DWORD pid, DWORD code) {
        return write(L"exit\t" + std::to_wstring(unix_milliseconds()) + L"\t" +
                     std::to_wstring(pid) + L"\t" + std::to_wstring(static_cast<int>(code)) + L"\n");
    }

    bool end(int code) {
        return write(L"end\t" + std::to_wstring(unix_milliseconds()) + L"\t" +
                     std::to_wstring(code) + L"\n");
    }

private:
    HANDLE handle_ = nullptr;
    fs::path path_;
    bool enabled_ = false;
    bool failed_ = false;

    static ULONGLONG unix_milliseconds() {
        FILETIME value{};
        GetSystemTimeAsFileTime(&value);
        const ULARGE_INTEGER ticks{{value.dwLowDateTime, value.dwHighDateTime}};
        return ticks.QuadPart / 10000ULL - 11644473600000ULL;
    }

    void fail(const wchar_t* reason) {
        if (!enabled_ || failed_) return;
        failed_ = true;
        std::wcerr << L"ERROR supervision journal: " << reason << L"." << std::endl;
    }

    bool write(const std::wstring& line) {
        if (!enabled_) return true;
        if (failed_ || !handle_) {
            fail(L"is unavailable");
            return false;
        }
        if (line.size() > static_cast<size_t>((std::numeric_limits<int>::max)())) {
            fail(L"record is too large");
            return false;
        }
        const int wide_size = static_cast<int>(line.size());
        const int utf8_size = WideCharToMultiByte(CP_UTF8, 0, line.data(), wide_size, nullptr, 0, nullptr, nullptr);
        if (utf8_size <= 0) {
            fail(L"UTF-8 conversion failed");
            return false;
        }
        std::string utf8(static_cast<size_t>(utf8_size), '\0');
        if (WideCharToMultiByte(CP_UTF8, 0, line.data(), wide_size, utf8.data(), utf8_size, nullptr, nullptr) != utf8_size) {
            fail(L"UTF-8 conversion failed");
            return false;
        }
        DWORD written = 0;
        if (!WriteFile(handle_, utf8.data(), static_cast<DWORD>(utf8.size()), &written, nullptr) ||
            written != utf8.size() || !FlushFileBuffers(handle_)) {
            fail(L"append or flush failed");
            return false;
        }
        return true;
    }
};

std::vector<fs::path> game_path_files(const fs::path& launcher_dir) {
    return {launcher_dir / L"cfg" / L"game_path.txt"};
}

fs::path saved_game_directory(const fs::path& launcher_dir) {
    for (const fs::path& candidate : game_path_files(launcher_dir)) {
        std::ifstream file(candidate, std::ios::binary);
        if (!file) continue;
        std::string text((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());
        if (text.starts_with("\xEF\xBB\xBF")) text.erase(0, 3);
        while (!text.empty() && (text.back() == '\r' || text.back() == '\n' || text.back() == ' ' || text.back() == '\t')) {
            text.pop_back();
        }
        if (text.empty()) continue;
        const fs::path directory(std::u8string(text.begin(), text.end()));
        // A stale saved selection must not hide the launcher-directory or
        // GTA6_GAME_DIR fallback below it.
        if (fs::is_regular_file(directory / kGameExe)) return directory;
    }
    return {};
}

void save_game_directory(const fs::path& launcher_dir, const fs::path& game_dir) {
    if (game_dir.empty()) return;
    const fs::path candidate = launcher_dir / L"cfg" / L"game_path.txt";
    const std::u8string utf8 = game_dir.u8string();
    std::error_code error;
    fs::create_directories(candidate.parent_path(), error);
    if (error) return;

    // Publish a complete value with an atomic replacement. Concurrent launcher
    // instances never truncate the live setting, and readers see either the
    // old complete path or the new complete path.
    static volatile LONG sequence = 0;
    const LONG ordinal = InterlockedIncrement(&sequence);
    const std::wstring suffix = L"-" + std::to_wstring(GetCurrentProcessId()) + L"-" +
                                std::to_wstring(GetTickCount64()) + L"-" + std::to_wstring(ordinal) + L".tmp";
    const fs::path temporary = candidate.wstring() + suffix;
    {
        std::ofstream file(temporary, std::ios::binary | std::ios::trunc);
        if (!file) return;
        file.write(reinterpret_cast<const char*>(utf8.data()), static_cast<std::streamsize>(utf8.size()));
        file.put('\n');
        file.flush();
        if (!file) return;
    }
    MoveFileExW(temporary.c_str(), candidate.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
    // The game still runs when the local setting cannot be published.
}

// Looks for the title executable at the root of `directory` and in a few
// levels below it (packed game folders often keep it under Content).
fs::path find_game_below(const fs::path& directory, int max_depth = 4) {
    if (directory.empty()) return {};
    std::error_code error;
    const fs::path direct = directory / kGameExe;
    if (fs::is_regular_file(direct, error)) return direct;
    if (!fs::is_directory(directory, error)) return {};
    fs::recursive_directory_iterator it(directory, fs::directory_options::skip_permission_denied, error);
    const fs::recursive_directory_iterator end;
    for (; !error && it != end; it.increment(error)) {
        if (it.depth() >= max_depth) it.disable_recursion_pending();
        if (!it->is_regular_file(error)) continue;
        if (CompareStringOrdinal(it->path().filename().c_str(), -1, kGameExe, -1, TRUE) == CSTR_EQUAL) {
            return it->path();
        }
    }
    return {};
}

fs::path choose_folder(const wchar_t* title, const fs::path& initial_dir) {
    std::wstring initial = initial_dir.wstring();
    BROWSEINFOW dialog{};
    dialog.lpszTitle = title;
    dialog.ulFlags = BIF_RETURNONLYFSDIRS | BIF_EDITBOX;
    dialog.lpfn = [](HWND window, UINT message, LPARAM, LPARAM data) -> int {
        if (message == BFFM_INITIALIZED && data != 0) {
            SendMessageW(window, BFFM_SETSELECTIONW, TRUE, data);
        }
        return 0;
    };
    dialog.lParam = reinterpret_cast<LPARAM>(initial.c_str());
    PIDLIST_ABSOLUTE selected = SHBrowseForFolderW(&dialog);
    if (!selected) return {};
    wchar_t path[32768]{};
    const bool ok = SHGetPathFromIDListW(selected, path) != 0;
    ILFree(selected);
    return ok ? fs::path(path) : fs::path{};
}

/// The configured game, then the environment, the install's content link and
/// finally a game placed beside the launcher.
fs::path locate_game(const fs::path& launcher_dir) {
    if (const fs::path saved = saved_game_directory(launcher_dir); !saved.empty()) {
        return saved / kGameExe;
    }
    if (fs::path found = find_game_below(environment_path(L"GTA6_GAME_DIR")); !found.empty()) {
        return found;
    }
    if (fs::path found = find_game_below(launcher_dir / L"content"); !found.empty()) {
        return found;
    }
    if (fs::is_regular_file(launcher_dir / kGameExe)) return launcher_dir / kGameExe;
    return {};
}

std::wstring quote(const fs::path& path) {
    // CommandLineToArgvW treats a run of backslashes specially when it reaches a quote. Doubling a trailing run keeps
    // a root such as C:\ inside its argument instead of letting the backslash escape the closing quote.
    const std::wstring value = path.wstring();
    std::wstring result = L"\"";
    size_t backslashes = 0;
    for (const wchar_t c : value) {
        if (c == L'\\') {
            ++backslashes;
            continue;
        }
        if (c == L'"') {
            result.append(backslashes * 2 + 1, L'\\');
            result.push_back(c);
        } else {
            result.append(backslashes, L'\\');
            result.push_back(c);
        }
        backslashes = 0;
    }
    result.append(backslashes * 2, L'\\');
    result.push_back(L'"');
    return result;
}

bool link_directory(const fs::path& link, const fs::path& target) {
    std::error_code error;
    if (fs::exists(link, error)) return fs::is_directory(link, error);
    fs::create_directories(link.parent_path(), error);
    if (error) return false;
    // An unprivileged symbolic link works when the developer mode allows it.
    fs::create_directory_symlink(target, link, error);
    if (!error && fs::is_directory(link, error)) return true;
    // Directory junctions need no administrator rights on NTFS.
    std::wstring command = L"cmd.exe /c mklink /J " + quote(link) + L" " + quote(target);
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    const BOOL created = CreateProcessW(nullptr, command.data(), nullptr, nullptr, FALSE,
                                        CREATE_NO_WINDOW, nullptr, nullptr, &startup, &process);
    if (!created) return false;
    WaitForSingleObject(process.hProcess, 60000);
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    error.clear();
    return fs::is_directory(link, error);
}

bool create_desktop_shortcut(const fs::path& target, const fs::path& working_dir,
                             const std::wstring& arguments) {
    wchar_t desktop[32768]{};
    if (SHGetFolderPathW(nullptr, CSIDL_DESKTOPDIRECTORY | CSIDL_FLAG_CREATE, nullptr, 0, desktop) != S_OK) {
        return false;
    }
    IShellLinkW* link = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&link)))) {
        return false;
    }
    link->SetPath(target.c_str());
    link->SetWorkingDirectory(working_dir.c_str());
    link->SetArguments(arguments.c_str());
    link->SetDescription(L"GTA VI");
    link->SetIconLocation(target.c_str(), 0);
    IPersistFile* file = nullptr;
    const HRESULT attached = link->QueryInterface(IID_PPV_ARGS(&file));
    bool saved = false;
    if (SUCCEEDED(attached)) {
        const fs::path shortcut = fs::path(desktop) / L"GTA VI.lnk";
        saved = SUCCEEDED(file->Save(shortcut.c_str(), TRUE));
        file->Release();
    }
    link->Release();
    return saved;
}

bool copy_if_present(const fs::path& source, const fs::path& destination) {
    std::error_code error;
    if (!fs::is_regular_file(source, error)) return false;
    fs::create_directories(destination.parent_path(), error);
    fs::copy_file(source, destination, fs::copy_options::overwrite_existing, error);
    return !error;
}

bool copy_tree_if_present(const fs::path& source, const fs::path& destination) {
    std::error_code error;
    if (!fs::is_directory(source, error)) return false;
    fs::copy(source, destination, fs::copy_options::recursive | fs::copy_options::overwrite_existing, error);
    return !error;
}

/// Whether `child` is `parent` or below it, comparing whole path components
/// case-insensitively as NTFS does.
bool path_within(const fs::path& child, const fs::path& parent) {
    std::error_code error;
    const fs::path c = fs::weakly_canonical(child, error);
    if (error) return false;
    const fs::path p = fs::weakly_canonical(parent, error);
    if (error) return false;
    auto ci = c.begin();
    for (auto pi = p.begin(); pi != p.end(); ++pi, ++ci) {
        if (ci == c.end() ||
            CompareStringOrdinal(ci->c_str(), -1, pi->c_str(), -1, TRUE) != CSTR_EQUAL) {
            return false;
        }
    }
    return true;
}

std::uintmax_t directory_size(const fs::path& root) {
    std::error_code error;
    if (!fs::is_directory(root, error)) return 0;
    std::uintmax_t total = 0;
    for (fs::recursive_directory_iterator it(root, fs::directory_options::skip_permission_denied, error), end;
         it != end; it.increment(error)) {
        if (error) {
            error.clear();
            continue;
        }
        if (it->is_regular_file(error)) total += it->file_size(error);
        error.clear();
    }
    return total;
}

/// A filesystem path as a TOML basic string (backslashes and quotes escaped).
std::string toml_path(const fs::path& path) {
    const std::u8string utf8 = path.u8string();
    std::string out;
    out.reserve(utf8.size() + 8);
    out.push_back('"');
    for (const char8_t c : utf8) {
        const char ch = static_cast<char>(c);
        if (ch == '\\' || ch == '"') out.push_back('\\');
        out.push_back(ch);
    }
    out.push_back('"');
    return out;
}

bool write_text_file(const fs::path& path, const std::string& text) {
    std::error_code error;
    fs::create_directories(path.parent_path(), error);
    if (error) return false;
    std::ofstream file(path, std::ios::binary | std::ios::trunc);
    if (!file) return false;
    file.write(text.data(), static_cast<std::streamsize>(text.size()));
    file.flush();
    return static_cast<bool>(file);
}

/// The installed game reads `GTA6.toml` from its working directory when the
/// desktop shortcut starts GTA6.exe; the launcher's warm-up reads the copy
/// under cfg through GTA6_CONFIG.
bool write_gta6_config(const fs::path& install) {
    const std::string text =
        "[paths]\n"
        "game_dir = " + toml_path(install / L"content" / L"Game") + "\n"
        "cache_dir = " + toml_path(install / L"cache") + "\n"
        "data_dir = " + toml_path(install / L"saves") + "\n";
    return write_text_file(install / L"GTA6.toml", text) &&
           write_text_file(install / L"cfg" / L"GTA6.toml", text);
}

/// Copies the complete title folder with robocopy's visible progress. A copy
/// of 208.6 GiB takes long enough that a progress window is required.
bool copy_game_tree(const fs::path& source, const fs::path& destination) {
    if (!fs::is_regular_file(source / kGameExe)) {
        show_error(L"La copie du jeu est impossible : game_scarlett_master.exe est absent du dossier source.");
        return false;
    }
    std::wstring command = L"robocopy.exe " + quote(source) + L" " + quote(destination) +
                           L" /E /COPY:DAT /DCOPY:DAT /R:1 /W:1 /NFL /NDL";
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    if (!CreateProcessW(nullptr, command.data(), nullptr, nullptr, FALSE, CREATE_NEW_CONSOLE,
                        nullptr, nullptr, &startup, &process)) {
        show_error(L"Impossible de démarrer la copie du jeu.");
        return false;
    }
    CloseHandle(process.hThread);
    WaitForSingleObject(process.hProcess, INFINITE);
    DWORD code = 8;
    if (!GetExitCodeProcess(process.hProcess, &code)) {
        show_error(L"Impossible de connaître le résultat de la copie du jeu.");
        CloseHandle(process.hProcess);
        return false;
    }
    CloseHandle(process.hProcess);
    if (code >= 8) {
        show_error((L"La copie du jeu a échoué (robocopy code " + std::to_wstring(code) + L").").c_str());
        return false;
    }
    return true;
}

/// Installs the two runtime executables, the complete title folder, the
/// configuration and the desktop shortcut. The source folder is never
/// modified. `package_dir` is the freshly built staging directory; empty
/// means the launcher's own folder.
bool install_to(const fs::path& launcher_dir, const fs::path& install, bool shortcut,
                bool quiet = false, const fs::path& package_dir = {}) {
    const fs::path package = package_dir.empty() ? launcher_dir : package_dir;
    if (!fs::is_regular_file(package / L"GTA6.exe") ||
        !fs::is_regular_file(package / L"Launcher.exe")) {
        show_error(L"Installation impossible : GTA6.exe et Launcher.exe compilés sont absents.");
        return false;
    }
    std::error_code error;
    const fs::path target = fs::absolute(install, error).lexically_normal();
    if (error) {
        show_error(L"Impossible de résoudre le dossier d'installation.");
        return false;
    }
    if (path_within(target, launcher_dir) || path_within(launcher_dir, target)) {
        show_error(L"Choisissez un dossier hors du dossier de travail : le jeu complet y est copié.");
        return false;
    }
    fs::create_directories(target, error);
    if (error) {
        show_error(L"Impossible de créer le dossier d'installation.");
        return false;
    }

    fs::path source_game = launcher_dir / L"content" / L"Game";
    if (!fs::is_regular_file(source_game / kGameExe)) {
        const fs::path found = locate_game(launcher_dir);
        if (!found.empty()) source_game = found.parent_path();
    }
    if (!fs::is_regular_file(source_game / kGameExe)) {
        const fs::path folder = choose_folder(
            L"Dossier de votre copie Xbox Series de GTA VI (contenant game_scarlett_master.exe)",
            saved_game_directory(launcher_dir));
        if (folder.empty()) return false;
        const fs::path found = find_game_below(folder);
        if (found.empty()) {
            show_error(L"game_scarlett_master.exe est introuvable dans ce dossier.");
            return false;
        }
        source_game = found.parent_path();
    }
    const fs::path target_game = target / L"content" / L"Game";
    if (fs::equivalent(source_game, target_game, error)) {
        show_error(L"Le dossier de destination est celui du jeu source.");
        return false;
    }

    const std::uintmax_t game_bytes = directory_size(source_game);
    const std::uintmax_t cache_bytes = directory_size(launcher_dir / L"cache");
    const std::uintmax_t saves_bytes = directory_size(launcher_dir / L"saves");
    const std::uintmax_t needed =
        game_bytes + cache_bytes + saves_bytes + (std::uintmax_t{1} << 30);
    ULARGE_INTEGER free_bytes{};
    if (GetDiskFreeSpaceExW(target.c_str(), nullptr, nullptr, &free_bytes) &&
        free_bytes.QuadPart < needed) {
        const std::uintmax_t missing =
            (needed - static_cast<std::uintmax_t>(free_bytes.QuadPart)) >> 30;
        show_error((L"Il manque " + std::to_wstring(missing) +
                    L" Gio libres sur ce disque pour installer GTA VI et ses données.")
                       .c_str());
        return false;
    }

    if (fs::is_directory(target_game, error) && !fs::is_empty(target_game, error) && !quiet) {
        const int replace = MessageBoxW(
            nullptr,
            L"Le dossier de destination contient déjà un jeu. Remplacer les fichiers existants ?",
            L"GTA VI - Installation",
            MB_YESNO | MB_ICONWARNING);
        if (replace != IDYES) return false;
    }

    fs::create_directories(target / L"content", error);
    if (!copy_if_present(package / L"GTA6.exe", target / L"GTA6.exe") ||
        !copy_if_present(package / L"Launcher.exe", target / L"Launcher.exe")) {
        show_error(L"Impossible de copier les exécutables de GTA VI.");
        return false;
    }
    copy_if_present(package / L"build-info.json", target / L"build-info.json");
    copy_if_present(launcher_dir / L"README.md", target / L"README.md");
    copy_tree_if_present(package / L"licenses", target / L"licenses");
    copy_tree_if_present(launcher_dir / L"cfg" / L"profiles", target / L"cfg" / L"profiles");
    copy_if_present(launcher_dir / L"cfg" / L"GTA6.example.toml", target / L"cfg" / L"GTA6.example.toml");
    for (const wchar_t* directory : {L"cfg", L"content", L"cache", L"logs", L"crash_logs", L"saves"}) {
        fs::create_directories(target / directory, error);
    }

    if (!copy_game_tree(source_game, target_game)) return false;
    copy_tree_if_present(launcher_dir / L"saves", target / L"saves");
    for (const wchar_t* sub : {L"shaders", L"pipelines", L"images"}) {
        copy_tree_if_present(launcher_dir / L"cache" / sub, target / L"cache" / sub);
    }
    save_game_directory(target, target_game);
    if (!write_gta6_config(target)) {
        show_error(L"Le jeu est copié, mais le fichier de configuration n'a pas pu être écrit.");
        return false;
    }

    const std::wstring arguments = L"run " + quote(target_game / kGameExe) + L" --execute";
    if (shortcut &&
        !create_desktop_shortcut(target / L"GTA6.exe", target, arguments) && !quiet) {
        show_info(L"Les fichiers sont installés, mais le raccourci du Bureau n'a pas pu être créé.");
    }
    if (!quiet) {
        show_info((L"GTA VI est installé dans :\n" + target.wstring() +
                   L"\n\nLe raccourci « GTA VI » du Bureau lance le jeu directement, sans ce lanceur.\n"
                   L"Votre copie source et le dossier de travail n'ont pas été modifiés.")
                      .c_str());
    }
    return true;
}

/// Builds the engine into the staging directory. The running launcher and the
/// source root are not touched, so this can run while the installer is open.
bool compile_game(const fs::path& launcher_dir) {
    const fs::path script =
        launcher_dir / L"sdk" / L"Tools" / L"Build" / L"build-for-install.ps1";
    if (!fs::is_regular_file(script)) return true;
    std::wstring command =
        L"powershell.exe -NoProfile -ExecutionPolicy Bypass -File " + quote(script);
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    if (!CreateProcessW(nullptr, command.data(), nullptr, nullptr, FALSE, CREATE_NEW_CONSOLE,
                        nullptr, launcher_dir.c_str(), &startup, &process)) {
        show_error(L"Impossible de lancer la compilation du jeu.");
        return false;
    }
    CloseHandle(process.hThread);
    WaitForSingleObject(process.hProcess, INFINITE);
    DWORD code = 1;
    if (!GetExitCodeProcess(process.hProcess, &code)) code = 1;
    CloseHandle(process.hProcess);
    if (code != 0) {
        show_error(L"La compilation du jeu a échoué. L'installation est arrêtée.");
        return false;
    }
    return true;
}

/// Compiles when the sources are present and returns the staging directory to
/// install from. An installed launcher without sources returns an empty
/// package and installs its own executables.
bool build_for_install(const fs::path& launcher_dir, fs::path& package) {
    package.clear();
    if (!fs::is_regular_file(launcher_dir / L"sdk" / L"Tools" / L"Build" /
                             L"build-for-install.ps1")) {
        return true;
    }
    if (!compile_game(launcher_dir)) return false;
    package = launcher_dir / L"sdk" / L"Build" / L"package" / L"release";
    if (!fs::is_regular_file(package / L"GTA6.exe")) {
        show_error(L"La compilation s'est terminée sans produire GTA6.exe.");
        return false;
    }
    return true;
}

bool install_game(const fs::path& launcher_dir) {
    fs::path initial = launcher_dir.parent_path() / L"GTA VI";
    std::error_code error;
    if (!fs::is_directory(initial, error)) initial = launcher_dir.parent_path();
    const fs::path install = choose_folder(
        L"Dossier d'installation de GTA VI (version complète : moteur compilé et 208,6 Gio "
        L"de jeu ; prévoir 210 Gio libres)",
        initial);
    if (install.empty()) return false;
    const int shortcut = MessageBoxW(
        nullptr,
        L"Créer un raccourci GTA VI sur le Bureau ?",
        L"GTA VI - Installation",
        MB_YESNO | MB_ICONQUESTION);
    fs::path package;
    if (!build_for_install(launcher_dir, package)) return false;
    return install_to(launcher_dir, install, shortcut == IDYES, false, package);
}

bool start_rebuild(const fs::path& launcher_dir) {
    const fs::path script = launcher_dir / L"sdk" / L"Tools" / L"Build" / L"rebuild-and-restart.ps1";
    if (!fs::is_regular_file(script)) {
        show_error(L"Les sources de développement ne sont pas présentes dans ce dossier installé.");
        return false;
    }
    const std::wstring command = L"powershell.exe -NoProfile -ExecutionPolicy Bypass -File " +
                                 quote(script) + L" -ParentProcessId " +
                                 std::to_wstring(GetCurrentProcessId()) + L" -Root " +
                                 quote(launcher_dir);
    std::wstring mutable_command = command;
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    const BOOL created = CreateProcessW(nullptr, mutable_command.data(), nullptr, nullptr, FALSE,
                                        CREATE_NEW_CONSOLE, nullptr, nullptr, &startup, &process);
    if (!created) {
        show_error(L"Impossible de démarrer la reconstruction.");
        return false;
    }
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    // Release Launcher.exe so the build can publish the new one.
    ExitProcess(0);
}

bool choose_and_link_game(const fs::path& launcher_dir, fs::path& game_exe) {
    const fs::path folder = choose_folder(
        L"Dossier de votre copie Xbox Series de GTA VI (contenant game_scarlett_master.exe)",
        saved_game_directory(launcher_dir));
    if (folder.empty()) return false;
    const fs::path found = find_game_below(folder);
    if (found.empty()) {
        show_error(L"game_scarlett_master.exe est introuvable dans ce dossier.");
        return false;
    }
    save_game_directory(launcher_dir, found.parent_path());
    if (fs::is_directory(launcher_dir / L"content")) {
        link_directory(launcher_dir / L"content" / L"Game", found.parent_path());
    }
    game_exe = found;
    return true;
}

int run_game(const fs::path& launcher_dir, const fs::path& game_exe);

/// The maintenance panel: the only place the development actions live.
void show_maintenance(const fs::path& launcher_dir, fs::path game_exe, bool has_source) {
    TASKDIALOG_BUTTON buttons[6]{};
    int count = 0;
    if (!game_exe.empty()) buttons[count++] = {1006, L"Préchauffer les shaders"};
    if (has_source) buttons[count++] = {1002, L"Reconstruire le moteur"};
    if (has_source) buttons[count++] = {1003, L"Installer GTA VI"};
    buttons[count++] = {1004, L"Choisir le dossier du jeu"};
    buttons[count++] = {1005, L"Quitter"};

    std::wstring content = game_exe.empty()
        ? L"Aucun jeu n'est encore configuré."
        : L"Jeu : " + game_exe.wstring();
    if (has_source) content += L"\nVersion de développement : reconstruction disponible.";
    content += L"\nLe raccourci « GTA VI » du Bureau lance le jeu ; ce lanceur ne l'exécute pas.";

    TASKDIALOGCONFIG config{};
    config.cbSize = sizeof(config);
    config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION;
    config.pszWindowTitle = L"GTA VI - Installation et maintenance";
    config.pszMainInstruction = L"Gestion de GTA VI";
    config.pszContent = content.c_str();
    config.pButtons = buttons;
    config.cButtons = static_cast<UINT>(count);
    config.nDefaultButton = buttons[0].nButtonID;
    int pressed = 0;
    if (FAILED(TaskDialogIndirect(&config, &pressed, nullptr, nullptr))) return;
    switch (pressed) {
        case 1006:
            if (!game_exe.empty()) start_warm(launcher_dir, game_exe);
            break;
        case 1002:
            start_rebuild(launcher_dir);
            break;
        case 1003:
            ExitProcess(install_game(launcher_dir) ? 0 : 1);
        case 1004:
            choose_and_link_game(launcher_dir, game_exe);
            break;
        default:
            break;
    }
}

struct ProcessJob {
    HANDLE handle = nullptr;
    HANDLE completion = nullptr;
};

ProcessJob create_process_job() {
    ProcessJob job;
    job.handle = CreateJobObjectW(nullptr, nullptr);
    if (!job.handle) return job;

    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if (!SetInformationJobObject(job.handle, JobObjectExtendedLimitInformation, &limits, sizeof(limits))) {
        CloseHandle(job.handle);
        job.handle = nullptr;
        return job;
    }

    // Associate the port while the job is empty. A completion port reports
    // every generation, including a gta6 process relaunched by lifecycle.
    // Process notifications are best-effort, so the job's active-process count
    // remains the authoritative completion condition in wait_for_process_job.
    job.completion = CreateIoCompletionPort(INVALID_HANDLE_VALUE, nullptr, 0, 0);
    if (!job.completion) {
        CloseHandle(job.handle);
        job.handle = nullptr;
        return job;
    }
    JOBOBJECT_ASSOCIATE_COMPLETION_PORT association{};
    association.CompletionKey = job.handle;
    association.CompletionPort = job.completion;
    if (!SetInformationJobObject(job.handle, JobObjectAssociateCompletionPortInformation, &association, sizeof(association))) {
        CloseHandle(job.completion);
        CloseHandle(job.handle);
        job.completion = nullptr;
        job.handle = nullptr;
    }
    return job;
}

int process_exit_code(HANDLE process) {
    DWORD code = 1;
    return GetExitCodeProcess(process, &code) ? static_cast<int>(code) : 1;
}

struct JobAccounting {
    ULONG_PTR active_processes = 0;
    ULONG_PTR total_processes = 0;
};

bool query_job_accounting(HANDLE job, JobAccounting& accounting) {
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION value{};
    DWORD returned = 0;
    if (!QueryInformationJobObject(
            job,
            JobObjectBasicAccountingInformation,
            &value,
            sizeof(value),
            &returned)) {
        return false;
    }
    accounting.active_processes = value.ActiveProcesses;
    accounting.total_processes = value.TotalProcesses;
    return true;
}

bool job_process_ids(HANDLE job, std::vector<DWORD>& ids) {
    // This information class is a variable-size structure, not a bare DWORD
    // array. Its own counts tell us when the first buffer was too small.
    std::vector<ULONG_PTR> buffer(64);
    constexpr size_t maximum_entries = static_cast<size_t>(MAXDWORD) / sizeof(ULONG_PTR);
    for (;;) {
        const DWORD capacity = static_cast<DWORD>(buffer.size() * sizeof(ULONG_PTR));
        DWORD returned = 0;
        if (!QueryInformationJobObject(
                job,
                JobObjectBasicProcessIdList,
                buffer.data(),
                capacity,
                &returned)) {
            if (GetLastError() != ERROR_MORE_DATA || buffer.size() >= maximum_entries) return false;
            buffer.resize(std::min(maximum_entries, buffer.size() * 2));
            continue;
        }
        const auto* list = reinterpret_cast<const JOBOBJECT_BASIC_PROCESS_ID_LIST*>(buffer.data());
        if (list->NumberOfProcessIdsInList < list->NumberOfAssignedProcesses) {
            if (static_cast<size_t>(list->NumberOfAssignedProcesses) > maximum_entries) return false;
            const size_t offset = offsetof(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
            const size_t bytes = offset + static_cast<size_t>(list->NumberOfAssignedProcesses) * sizeof(ULONG_PTR);
            const size_t required = (bytes + sizeof(ULONG_PTR) - 1) / sizeof(ULONG_PTR);
            if (required <= buffer.size()) return false;
            buffer.resize(std::min(maximum_entries, std::max(required, buffer.size() * 2)));
            continue;
        }
        if (list->NumberOfProcessIdsInList > list->NumberOfAssignedProcesses) return false;
        ids.clear();
        ids.reserve(list->NumberOfProcessIdsInList);
        for (DWORD i = 0; i < list->NumberOfProcessIdsInList; ++i) {
            ids.push_back(static_cast<DWORD>(list->ProcessIdList[i]));
        }
        return true;
    }
}

bool is_process_in_job(HANDLE process, HANDLE job) {
    BOOL member = FALSE;
    return IsProcessInJob(process, job, &member) != 0 && member != 0;
}

struct ChildStatus {
    HANDLE process = nullptr;
    bool exit_seen = false;
    bool exit_recorded = false;
    bool ignored = false;
};

// 1 = conhost, 0 = another image, -1 = the image could not be identified.
int console_host_status(HANDLE process) {
    wchar_t image[32768]{};
    DWORD size = static_cast<DWORD>(std::size(image));
    if (!QueryFullProcessImageNameW(process, 0, image, &size)) return -1;
    wchar_t system_directory[32768]{};
    const DWORD system_size = GetSystemDirectoryW(system_directory, static_cast<DWORD>(std::size(system_directory)));
    if (system_size == 0 || system_size >= std::size(system_directory)) return -1;
    const fs::path expected = fs::path(std::wstring(system_directory, system_size)) / L"conhost.exe";
    // Only the operating system's own console host is ignored. A title helper
    // that merely shares its basename must still contribute its exit status.
    return CompareStringOrdinal(image, static_cast<int>(size), expected.c_str(), -1, TRUE) == CSTR_EQUAL ? 1 : 0;
}

int wait_for_process_job(const ProcessJob& job, HANDLE root_process, DWORD root_pid, SupervisionJournal& journal) {
    std::unordered_map<DWORD, ChildStatus> children;
    int result = 0;
    bool uncertain = false;
    bool wait_failed = false;

    const auto open_child = [&](DWORD pid) {
        if (pid == root_pid || children.contains(pid)) return;
        HANDLE process = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if (!process || !is_process_in_job(process, job.handle)) {
            // A notification can race a very short-lived process and PID
            // reuse. Never retain or query an unrelated recycled process.
            if (process) CloseHandle(process);
            uncertain = true;
            return;
        }
        ChildStatus child;
        child.process = process;
        const int console_host = console_host_status(process);
        if (console_host < 0) {
            CloseHandle(process);
            uncertain = true;
            return;
        }
        if (console_host == 1) {
            // CREATE_NEW_CONSOLE puts conhost in the job. Its normal close
            // code is not an engine failure and must not mask the title's.
            // Keep its handle until the end so Windows cannot recycle its PID.
            child.ignored = true;
        }
        if (!journal.start(process, pid)) {
            CloseHandle(process);
            wait_failed = true;
            return;
        }
        children.emplace(pid, child);
    };

    const auto record_exit = [&](DWORD pid) {
        if (pid == root_pid) return;
        const auto found = children.find(pid);
        if (found == children.end()) {
            // Without a previously retained handle this PID can no longer be
            // queried safely. Never turn an unobserved failure into success.
            uncertain = true;
            return;
        }
        ChildStatus& child = found->second;
        if (child.exit_recorded) return;
        const int code = process_exit_code(child.process);
        if (!journal.exit(pid, static_cast<DWORD>(code))) {
            wait_failed = true;
            return;
        }
        child.exit_recorded = true;
        if (child.ignored) return;
        child.exit_seen = true;
        if (code != 0) result = code;
    };

    const auto drain_messages = [&]() {
        for (;;) {
            DWORD message = 0;
            ULONG_PTR key = 0;
            LPOVERLAPPED overlapped = nullptr;
            if (!GetQueuedCompletionStatus(job.completion, &message, &key, &overlapped, 0)) {
                const DWORD error = GetLastError();
                if (error != WAIT_TIMEOUT) wait_failed = true;
                return;
            }
            if (key != reinterpret_cast<ULONG_PTR>(job.handle)) {
                uncertain = true;
                continue;
            }
            if (message == JOB_OBJECT_MSG_NEW_PROCESS ||
                message == JOB_OBJECT_MSG_EXIT_PROCESS ||
                message == JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS) {
                if (overlapped == nullptr) {
                    uncertain = true;
                    continue;
                }
                const DWORD pid = static_cast<DWORD>(reinterpret_cast<ULONG_PTR>(overlapped));
                if (message == JOB_OBJECT_MSG_NEW_PROCESS) {
                    open_child(pid);
                } else {
                    record_exit(pid);
                }
            }
        }
    };

    // Notifications are best-effort, so census the live job as well. Retaining
    // every observed handle prevents PID reuse; TotalProcesses then proves that
    // no short-lived generation escaped both the census and the notifications.
    // A normal job without an end-of-job time limit does not signal merely
    // because its last process exits: ActiveProcesses is authoritative.
    bool job_empty = false;
    for (;;) {
        drain_messages();
        if (wait_failed) break;

        JobAccounting accounting{};
        std::vector<DWORD> active_ids;
        if (!query_job_accounting(job.handle, accounting) || !job_process_ids(job.handle, active_ids)) {
            wait_failed = true;
            break;
        }
        for (const DWORD pid : active_ids) open_child(pid);
        drain_messages();
        if (wait_failed) break;

        if (accounting.active_processes == 0) {
            JobAccounting final_accounting{};
            if (!query_job_accounting(job.handle, final_accounting)) {
                wait_failed = true;
                break;
            }
            const ULONG_PTR observed = static_cast<ULONG_PTR>(children.size()) + 1;  // root + children
            if (final_accounting.active_processes != 0 || final_accounting.total_processes != observed) {
                uncertain = true;
            }
            job_empty = true;
            break;
        }

        const DWORD wait = WaitForSingleObject(job.handle, 100);
        if (wait == WAIT_FAILED) {
            wait_failed = true;
            break;
        }
    }
    drain_messages();

    if (job_empty) {
        if (WaitForSingleObject(root_process, INFINITE) != WAIT_OBJECT_0) wait_failed = true;
        const int root_code = process_exit_code(root_process);
        if (!journal.exit(root_pid, static_cast<DWORD>(root_code))) wait_failed = true;
        if (root_code != 0) result = root_code;
    }

    for (auto& [pid, child] : children) {
        if (pid == root_pid) continue;
        if (job_empty && !child.exit_recorded) {
            if (WaitForSingleObject(child.process, INFINITE) == WAIT_OBJECT_0) {
                const int code = process_exit_code(child.process);
                if (!journal.exit(pid, static_cast<DWORD>(code))) wait_failed = true;
                child.exit_recorded = true;
                if (!child.ignored && code != 0 && result == 0) result = code;
            } else {
                uncertain = true;
            }
        }
        CloseHandle(child.process);
    }
    if (wait_failed || uncertain || !journal.healthy()) return 1;
    return result;
}

int run_supervised_game(const fs::path& launcher_dir, const fs::path& game_exe, SupervisionJournal& journal) {
    const fs::path game_dir = game_exe.parent_path();
    const fs::path runtime = launcher_dir / L"GTA6Runtime.exe";
    const fs::path gta6 = launcher_dir / L"GTA6.exe";

    fs::path runner;
    std::wstring arguments;
    // The native runtime remains a development fallback when the main engine is not packaged.
    if (fs::is_regular_file(gta6)) {
        runner = gta6;
        arguments = L"run " + quote(game_exe) + L" --execute";
    } else if (fs::is_regular_file(runtime)) {
        if (!fs::is_regular_file(launcher_dir / L"GTA6TLS.dll")) {
            show_error(L"GTA6TLS.dll est absent. Placez-le à côté de GTA6Runtime.exe et de Launcher.exe.");
            return 1;
        }
        runner = runtime;
        arguments = L"--run " + quote(game_exe) + L" --game-dir " + quote(game_dir);
    } else {
        show_error(L"Aucun moteur trouvé. Placez GTA6.exe à côté de Launcher.exe.");
        return 1;
    }

    // Keep the installed game's caches, saves and configuration together,
    // and apply exactly the settings the shader warm-up used.
    set_game_environment(launcher_dir);

    ProcessJob job = create_process_job();
    if (!job.handle) {
        show_error(L"Impossible de créer le groupe de processus qui maintient le moteur et ses relances ensemble.");
        return 1;
    }

    // Assign the child to the job during CreateProcess. Creating it running
    // and assigning it afterward leaves a window in which it can spawn an
    // unsupervised child. PROC_THREAD_ATTRIBUTE_JOB_LIST closes that window.
    SIZE_T attribute_size = 0;
    constexpr DWORD attribute_count = 4;  // job list + optional stdin/stdout/stderr handle list
    const BOOL sized = InitializeProcThreadAttributeList(nullptr, attribute_count, 0, &attribute_size);
    if ((!sized && GetLastError() != ERROR_INSUFFICIENT_BUFFER) || attribute_size == 0) {
        CloseHandle(job.handle);
        CloseHandle(job.completion);
        show_error(L"Impossible de préparer le groupe de processus du moteur.");
        return 1;
    }
    std::vector<unsigned char> attribute_storage(attribute_size);
    auto* attributes = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(attribute_storage.data());
    if (!InitializeProcThreadAttributeList(attributes, attribute_count, 0, &attribute_size)) {
        CloseHandle(job.handle);
        CloseHandle(job.completion);
        show_error(L"Impossible de préparer le groupe de processus du moteur.");
        return 1;
    }
    if (!UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST, &job.handle, sizeof(job.handle), nullptr, nullptr)) {
        DeleteProcThreadAttributeList(attributes);
        CloseHandle(job.handle);
        CloseHandle(job.completion);
        show_error(L"Impossible d'associer le moteur à son groupe de processus.");
        return 1;
    }

    std::wstring command = quote(runner) + L" " + arguments;
    STARTUPINFOEXW startup{};
    startup.StartupInfo.cb = sizeof(startup);
    startup.lpAttributeList = attributes;

    // Play/Profile redirect the launcher's standard streams. Duplicate only
    // those handles as inheritable so the supervised Engine and its relaunches
    // write to the same logs instead of disappearing into a new console.
    const auto valid_standard = [](DWORD kind) {
        const HANDLE source = GetStdHandle(kind);
        return source != nullptr && source != INVALID_HANDLE_VALUE;
    };
    const auto duplicate_standard = [](DWORD kind, HANDLE& duplicate) {
        const HANDLE source = GetStdHandle(kind);
        return DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &duplicate,
                               0, TRUE, DUPLICATE_SAME_ACCESS) != 0;
    };
    const bool has_any_stream = valid_standard(STD_INPUT_HANDLE) ||
                                valid_standard(STD_OUTPUT_HANDLE) ||
                                valid_standard(STD_ERROR_HANDLE);
    const bool has_all_streams = valid_standard(STD_INPUT_HANDLE) &&
                                 valid_standard(STD_OUTPUT_HANDLE) &&
                                 valid_standard(STD_ERROR_HANDLE);
    HANDLE child_stdin = nullptr;
    HANDLE child_stdout = nullptr;
    HANDLE child_stderr = nullptr;
    if ((has_any_stream && !has_all_streams) ||
        (has_all_streams && (!duplicate_standard(STD_INPUT_HANDLE, child_stdin) ||
                             !duplicate_standard(STD_OUTPUT_HANDLE, child_stdout) ||
                             !duplicate_standard(STD_ERROR_HANDLE, child_stderr)))) {
        if (child_stdin) CloseHandle(child_stdin);
        if (child_stdout) CloseHandle(child_stdout);
        if (child_stderr) CloseHandle(child_stderr);
        DeleteProcThreadAttributeList(attributes);
        CloseHandle(job.handle);
        CloseHandle(job.completion);
        show_error(L"Impossible de préparer les flux standard du moteur.");
        return 1;
    }
    if (has_all_streams) {
        startup.StartupInfo.hStdInput = child_stdin;
        startup.StartupInfo.hStdOutput = child_stdout;
        startup.StartupInfo.hStdError = child_stderr;
        startup.StartupInfo.dwFlags |= STARTF_USESTDHANDLES;
        HANDLE inherited[] = {child_stdin, child_stdout, child_stderr};
        // With handle inheritance enabled, Windows otherwise passes every
        // inheritable launcher handle, not just the standard streams above.
        if (!UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                       inherited, sizeof(inherited), nullptr, nullptr)) {
            if (child_stdin) CloseHandle(child_stdin);
            if (child_stdout) CloseHandle(child_stdout);
            if (child_stderr) CloseHandle(child_stderr);
            DeleteProcThreadAttributeList(attributes);
            CloseHandle(job.handle);
            CloseHandle(job.completion);
            show_error(L"Impossible de limiter les flux hérités par le moteur.");
            return 1;
        }
    }
    PROCESS_INFORMATION process{};
    const BOOL created = CreateProcessW(
        runner.c_str(),
        command.data(),
        nullptr,
        nullptr,
        has_all_streams ? TRUE : FALSE,
        CREATE_NEW_CONSOLE | EXTENDED_STARTUPINFO_PRESENT,
        nullptr,
        launcher_dir.c_str(),
        reinterpret_cast<LPSTARTUPINFOW>(&startup),
        &process);
    const DWORD create_error = created ? ERROR_SUCCESS : GetLastError();
    DeleteProcThreadAttributeList(attributes);
    if (child_stdin) CloseHandle(child_stdin);
    if (child_stdout) CloseHandle(child_stdout);
    if (child_stderr) CloseHandle(child_stderr);
    if (!created) {
        CloseHandle(job.handle);
        CloseHandle(job.completion);
        show_error((L"Impossible de démarrer le moteur (erreur Windows " + std::to_wstring(create_error) + L").").c_str());
        return 1;
    }

    CloseHandle(process.hThread);
    if (!journal.start(process.hProcess, process.dwProcessId)) {
        CloseHandle(process.hProcess);
        CloseHandle(job.handle);  // KILL_ON_JOB_CLOSE also covers a failed journal write.
        if (job.completion) CloseHandle(job.completion);
        return 1;
    }
    const int result = wait_for_process_job(job, process.hProcess, process.dwProcessId, journal);
    CloseHandle(process.hProcess);
    // KILL_ON_JOB_CLOSE is also the safety net if this launcher disappears:
    // no relaunched gta6 process is left behind.
    CloseHandle(job.handle);
    if (job.completion) CloseHandle(job.completion);
    return result;
}

int run_game(const fs::path& launcher_dir, const fs::path& game_exe) {
    SupervisionJournal journal;
    if (!journal.healthy()) return 1;
    const int result = run_supervised_game(launcher_dir, game_exe, journal);
    if (!journal.end(result)) return 1;
    return journal.healthy() ? result : 1;
}

}  // namespace

int WINAPI wWinMain(HINSTANCE, HINSTANCE, PWSTR, int) {
    const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    INITCOMMONCONTROLSEX controls{sizeof(controls), ICC_STANDARD_CLASSES};
    InitCommonControlsEx(&controls);

    const fs::path launcher_dir = launcher_directory();
    if (launcher_dir.empty()) return 1;
    const bool has_source = fs::is_regular_file(launcher_dir / L"sdk" / L"Engine" / L"Cargo.toml");

    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    if (argv == nullptr || argc > 4) {
        if (argv != nullptr) LocalFree(argv);
        show_error(L"Utilisation : lancez Launcher.exe sans argument. "
                   L"Options développeur : --maintenance, --install, --setup.");
        return 2;
    }

    fs::path game_exe;
    fs::path game_dir;
    fs::path install_target;
    bool direct_install = false;
    bool install_shortcut = true;
    bool setup = false;
    bool install = false;
    bool maintenance = false;
    if (argc >= 2) {
        const std::wstring argument = argv[1];
        if (CompareStringOrdinal(argument.c_str(), -1, L"--install-to", -1, TRUE) == CSTR_EQUAL) {
            if (argc < 3) {
                LocalFree(argv);
                show_error(L"--install-to attend un dossier.");
                return 2;
            }
            direct_install = true;
            install_target = fs::path(argv[2]);
            if (argc == 4) {
                if (CompareStringOrdinal(argv[3], -1, L"--no-shortcut", -1, TRUE) != CSTR_EQUAL) {
                    LocalFree(argv);
                    show_error(L"Option inconnue apres --install-to.");
                    return 2;
                }
                install_shortcut = false;
            }
        } else if (argc > 2) {
            LocalFree(argv);
            show_error(L"Utilisation : lancez Launcher.exe sans argument.");
            return 2;
        } else if (CompareStringOrdinal(argument.c_str(), -1, L"--setup", -1, TRUE) == CSTR_EQUAL) {
            setup = true;
        } else if (CompareStringOrdinal(argument.c_str(), -1, L"--install", -1, TRUE) == CSTR_EQUAL) {
            install = true;
        } else if (CompareStringOrdinal(argument.c_str(), -1, L"--maintenance", -1, TRUE) == CSTR_EQUAL) {
            maintenance = true;
        } else {
            const fs::path selected = argument;
            if (fs::is_directory(selected)) {
                game_dir = selected;
            } else if (fs::is_regular_file(selected)) {
                game_exe = selected;
            }
        }
    }
    LocalFree(argv);

    if (direct_install) {
        fs::path package;
        if (!build_for_install(launcher_dir, package)) {
            if (SUCCEEDED(com)) CoUninitialize();
            return 1;
        }
        const bool installed =
            install_to(launcher_dir, install_target, install_shortcut, true, package);
        if (SUCCEEDED(com)) CoUninitialize();
        return installed ? 0 : 1;
    }
    if (install) {
        const bool installed = install_game(launcher_dir);
        if (SUCCEEDED(com)) CoUninitialize();
        return installed ? 0 : 1;
    }
    if (!game_dir.empty()) game_exe = find_game_below(game_dir);
    if (game_exe.empty()) game_exe = locate_game(launcher_dir);

    if (setup) {
        choose_and_link_game(launcher_dir, game_exe);
        game_exe = locate_game(launcher_dir);
    }

    const bool shift = (GetAsyncKeyState(VK_SHIFT) & 0x8000) != 0;
    if (maintenance || shift) {
        show_maintenance(launcher_dir, game_exe, has_source);
        if (SUCCEEDED(com)) CoUninitialize();
        return 0;
    }

    // The launcher installs and maintains; it never starts the game. The
    // desktop shortcut targets the installed GTA6.exe directly.
    if (has_source) {
        const bool installed = install_game(launcher_dir);
        if (SUCCEEDED(com)) CoUninitialize();
        return installed ? 0 : 1;
    }
    show_info(L"GTA VI est installé dans ce dossier.\n\n"
              L"Lancez le raccourci « GTA VI » du Bureau pour jouer.\n\n"
              L"Pour la maintenance, maintenez Maj en ouvrant ce lanceur.");
    if (SUCCEEDED(com)) CoUninitialize();
    return 0;
}
