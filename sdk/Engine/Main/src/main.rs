//! `GTA6`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

// The delivered game must open without a console flashing behind it. Keep the
// console subsystem for diagnostics builds so profiling output remains visible.
#![cfg_attr(not(feature = "diagnostics"), windows_subsystem = "windows")]

mod census;
mod inspect;
mod run;
mod shader;
mod translate;

/// A GUI-subsystem process does not automatically inherit a terminal's standard
/// streams. Argument-bearing invocations are still a CLI, so attach to the
/// parent console and reopen missing streams before clap writes help or errors.
/// The no-argument desktop shortcut deliberately skips this path.
#[cfg(all(windows, not(feature = "diagnostics")))]
fn attach_parent_console_for_cli() {
    use std::env::args_os;

    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetStdHandle,
    };

    if args_os().len() == 1 {
        return;
    }

    // SAFETY: these are process-lifetime console/standard-handle APIs called
    // before the runtime starts worker threads or parses any command line.
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (kind, name) in [
            (STD_INPUT_HANDLE, windows_sys::core::w!("CONIN$")),
            (STD_OUTPUT_HANDLE, windows_sys::core::w!("CONOUT$")),
            (STD_ERROR_HANDLE, windows_sys::core::w!("CONOUT$")),
        ] {
            let current = GetStdHandle(kind);
            if current.is_null() || current == INVALID_HANDLE_VALUE {
                let handle = CreateFileW(
                    name,
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                );
                if handle != INVALID_HANDLE_VALUE {
                    SetStdHandle(kind, handle);
                }
            }
        }
    }
}

/// Desktop scaling must not resample the game's swap chain. Per-Monitor V2
/// makes the title window's client coordinates physical pixels on its monitor,
/// so a 16:9 viewport lands on exact 21:9 pillarbox boundaries.
#[cfg(windows)]
fn use_physical_desktop_pixels() {
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };

    // SAFETY: called once at process start, before the title creates a window.
    // A failure leaves Windows' default awareness in place.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "GTA6",
    version,
    about = "Run an Xbox Series title natively on Windows"
)]
struct Cli {
    /// Omitted when GTA6.exe is double-clicked: it then runs the configured
    /// game directly (the desktop shortcut's behaviour without arguments).
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the configured
    /// game and test-title directories.
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Translate the shaders of a title's archives into the cache and make
    /// their compute pipelines, so that a run finds them there.
    Warm {
        paths: Vec<PathBuf>,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
        /// Only translate: no host pipelines.
        #[arg(long)]
        no_pipelines: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`GTA6_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
        /// Warm the run's shader cache: a file of shader hashes (the 16
        /// hex digits a run's log names a shader by, anywhere in a line);
        /// the containers with those hashes are translated into the
        /// cache and nothing else is done. Set `GTA6_HOST_WAVE` and
        /// `GTA6_VIEW_LIMIT` to what the run's log says of the host.
        #[arg(long)]
        warm: Option<PathBuf>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory);
        /// `GTA6_CONSOLE=series-s` also picks the Series S.
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the resolved configuration and check it.
    Config,
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

/// The settings the launcher used to apply for play. A direct `GTA6.exe`
/// started from the desktop shortcut has no launcher process to set them, so
/// the engine applies the same measured defaults itself. Values already in the
/// environment win, exactly as they did with the launcher.
fn apply_play_defaults() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()));
    if let Some(dir) = &exe_dir {
        // An installed copy keeps its cache and saves beside GTA6.exe. A
        // double-click must find them without the launcher's environment.
        for (name, sub) in [("GTA6_CACHE_DIR", "cache"), ("GTA6_DATA_DIR", "saves")] {
            if std::env::var_os(name).is_none() {
                let path = dir.join(sub);
                if path.is_dir() {
                    // SAFETY: called at the top of main, before any other thread exists.
                    unsafe { std::env::set_var(name, &path) };
                }
            }
        }
    }
    for (name, value) in [
        // The delivered game starts borderless fullscreen on the primary
        // display. Set GTA6_FULLSCREEN=0 for a diagnostic windowed run.
        ("GTA6_FULLSCREEN", "1"),
        ("GTA6_TEXTURE_GUARD", "0"),
        // The title's ~190 textures that the write watch cannot see (the guard
        // above is off as delivered) were being hashed whole at every frame —
        // 189 textures and 139,1 MB, 47,3 ms of hashing. Paired 300 s
        // measurement on the played binary (29/11, r53, same build, two fresh
        // saves, only this name changing): 31 textures and 37,2 MB, 11,2 ms,
        // preparation 169,2 → 112,1 ms (-34 %), median frame 286,7 → 279,3 ms,
        // mean 509,7 → 423,8 ms (-17 %), worst frame 3 250 → 1 474 ms; no
        // statistic went back. Four captures of the same cutscene with it on
        // (r54) show the same posters, skin and cloth as with it off: the
        // change defers a re-hash by eight frames, and the same deferral
        // already runs on the views. GTA6_TEX_TURN=0 puts the per-frame hash
        // back for an isolated run.
        ("GTA6_TEX_TURN", "1"),
        // A title copy used to bring every pending refresh of its submission up
        // to date, which is where ~2,7 us of each of its ~14 200 copies went
        // (the anatomy of 29/11). With GTA6_FLUSH_OVERLAP=1 only the refreshes
        // whose range the copy writes into are flushed and the rest share one
        // later write-watch ask, so no pixel is at stake: a refresh of a range
        // the copy does not touch cannot read different bytes because of it.
        // The work it avoids is real — two paired 300 s runs on the delivered
        // binary (1/12, r81b + r81c, same file, same fingerprint, same cache,
        // 36 draw-matched cases) put copies at -23,2 % (p < 0,001), preparation
        // -5,9 %, texture hashing -15,4 %, waiting on the GPU -8,1 %, copying
        // back -9,5 %. The frame did not follow: 485,15 -> 485,80 ms, +0,1 %,
        // 19 cases down out of 36, p ~ 0,88. My diagnostics pair (r80) had said
        // -20,0 % (p ~ 0,015), and that is what I shipped on — so on the build
        // the founder plays, my preparation was not the binding constraint.
        // Kept off by default until a frame gain is measured on a delivered
        // binary; =1 still turns it on for an isolated run, and a future lever
        // that buys GPU time may want this CPU headroom.
        ("GTA6_FLUSH_OVERLAP", "0"),
        ("GTA6_SHADER_OPT", "0"),
        ("GTA6_TEXTURE_ROOM_PERCENT", "94"),
        ("GTA6_LATE_WAIT", "3"),
        ("GTA6_PIPELINE_WAIT_MS", "24"),
        ("GTA6_POOL_NO_ASSERT", "1"),
        ("GTA6_AMBIENT", "0.6"),
        ("GTA6_ASYNC_SUBMIT", "1"),
        ("GTA6_QUEUE2", "1"),
        ("GTA6_ASYNC_PRESENT", "1"),
        ("GTA6_TEXTURE_NO_WAIT", "1"),
        ("GTA6_BACK_OWN_VIEW", "1"),
        ("GTA6_JOIN_PARTS", "1"),
        // Paired 4K measurement (28/11, same binary, two identical saves, only
        // this name changing): 326,70 → 312,05 ms median frame, -4,49 %, and
        // 2 443,8 journal reads a frame answered without the exclusive lock
        // with none needing the write-lock recheck. GTA6_JOURNAL_SHARED=0 puts
        // the exclusive lock back for an isolated run.
        ("GTA6_JOURNAL_SHARED", "1"),
        // The title's own AMD FidelityFX loader runs as the ordinary x64 dll
        // it is, so the upscaler behind it can be mapped and the five entry
        // points our `fsr` module answers have something to forward to.
        // GTA6_FFX_TITLE_DLL=0 puts the title's loader back out of the game.
        ("GTA6_FFX_TITLE_DLL", "1"),
        // OptiScaler's source-controlled ini keeps the first integration at
        // native 4K, ratio 1.0, no frame generation and no added sharpening.
        // OptiScaler stays packaged but off by default; it is diagnostic only.
        ("GTA6_OPTISCALER", "0"),
    ] {
        if std::env::var_os(name).is_none() {
            // SAFETY: called at the top of main, before any other thread exists.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

fn main() -> Result<()> {
    #[cfg(windows)]
    use_physical_desktop_pixels();
    #[cfg(all(windows, not(feature = "diagnostics")))]
    attach_parent_console_for_cli();
    apply_play_defaults();
    gta6_core::logging::init("info");
    // The audio recorder `run` starts for `GTA6_AUDIO_CAPTURE`.
    #[cfg(all(windows, feature = "diagnostics"))]
    if gta6_platform::modules::audio::capture::child() {
        return Ok(());
    }
    let cli = Cli::parse();
    match cli.command {
        Some(command) => match command {
            Command::Inspect {
                file,
                imports,
                exports,
            } => inspect::run(&file, imports, exports),
            Command::Census {
                paths,
                strict,
                missing,
            } => census::run(paths, strict, missing),
            Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
            Command::ShaderInfo {
                paths,
                verbose,
                disasm,
            } => shader::run(paths, verbose || disasm, disasm),
            Command::Warm {
                paths,
                jobs,
                no_pipelines,
            } => translate::warm_all(paths, jobs, !no_pipelines),
            Command::Translate {
                paths,
                validate,
                pipelines,
                list,
                jobs,
                warm,
            } => {
                // `GTA6_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
                if let Some(n) = std::env::var("GTA6_VIEW_LIMIT")
                    .ok()
                    .and_then(|v| v.parse().ok())
                {
                    gta6_shader::emit::set_view_heap_limit(n);
                }
                // `GTA6_HOST_WAVE=32`: translate as for a GPU whose waves are at most 32 lanes
                if let Some(n) = std::env::var("GTA6_HOST_WAVE")
                    .ok()
                    .and_then(|v| v.parse().ok())
                {
                    gta6_shader::emit::set_host_max_wave(n);
                }
                if let Some(file) = warm {
                    return translate::warm(paths, &file, jobs);
                }
                translate::run(paths, validate, pipelines, list, jobs)
            }
            Command::Run {
                exe,
                unimplemented,
                strict,
                execute,
                console,
                title_args: _,
            } => {
                // `GTA6_CONSOLE=series-s` (for launchers): the Series S profile without the flag.
                let console = match std::env::var("GTA6_CONSOLE").as_deref() {
                    Ok("series-s") => Console::SeriesS,
                    _ => console,
                };
                run::run(&exe, unimplemented, strict, execute, console)
            }
            Command::Config => show_config(),
        },
        None => run_default(),
    }
}

/// Double-clicking GTA6.exe has no subcommand. Run the game the installation
/// configured, or the `content\Game` folder beside the executable, with the
/// same defaults as the desktop shortcut.
fn run_default() -> Result<()> {
    let config = gta6_core::Config::load()?;
    let exe_dir_game = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
        .map(|dir| dir.join("content").join("Game"));
    let game_dir = config.game_dir.clone().or(exe_dir_game);
    let Some(game_dir) = game_dir else {
        anyhow::bail!(
            "Aucun jeu configuré : placez GTA VI sous content\\Game ou renseignez GTA6.toml."
        );
    };
    let exe = game_dir.join("game_scarlett_master.exe");
    if !exe.is_file() {
        anyhow::bail!(
            "game_scarlett_master.exe est introuvable dans {}",
            game_dir.display()
        );
    }
    let console = match std::env::var("GTA6_CONSOLE").as_deref() {
        Ok("series-s") => Console::SeriesS,
        _ => Console::SeriesX,
    };
    run::run(&exe, Unimplemented::Trap, false, true, console)
}

fn show_config() -> Result<()> {
    let cfg = gta6_core::Config::load()?;
    let status = |p: &Option<PathBuf>| match p {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!(
        "config file : {}",
        cfg.source
            .as_ref()
            .map_or("(none)".into(), |p| p.display().to_string())
    );
    println!("game_dir    : {}", status(&cfg.game_dir));
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for t in &cfg.test_titles {
        println!("test_title  : {}", status(&Some(t.clone())));
    }
    for p in cfg
        .game_dir
        .iter()
        .chain(&cfg.test_titles)
        .chain([&cfg.cache_dir, &cfg.data_dir])
    {
        if let Err(e) = gta6_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the configured game + test titles.
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let cfg = gta6_core::Config::load()?;
    let all: Vec<PathBuf> = cfg.game_dir.into_iter().chain(cfg.test_titles).collect();
    anyhow::ensure!(
        !all.is_empty(),
        "no paths given and none configured (see GTA6.example.toml)"
    );
    Ok(all)
}
