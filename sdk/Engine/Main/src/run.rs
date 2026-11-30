use std::path::Path;

use anyhow::{Context, Result};

use crate::{Console, Unimplemented};

#[cfg(windows)]
pub fn run(
    exe: &Path,
    unimplemented: Unimplemented,
    strict: bool,
    execute: bool,
    console: Console,
) -> Result<()> {
    use gta6_loader::{BindReport, UnimplementedPolicy, WithTitleDlls};
    use gta6_platform::{HleResolver, HostPolicy};
    use std::sync::Arc;

    // A title that relaunched itself: the old process must be gone first.
    gta6_platform::modules::lifecycle::wait_for_previous();
    // OptiScaler must install its D3D12 and FidelityFX hooks before the engine
    // creates its first host device. Missing runtime files leave the Xbox
    // loader as the provider; they do not prevent the game from starting.
    let optiscaler = gta6_platform::modules::fsr::preload();
    println!(
        "upscaler       {}",
        if optiscaler {
            "OptiScaler PC bridge loaded (dispatch not yet proven)"
        } else {
            "title FidelityFX loader only"
        }
    );
    let cfg = gta6_core::Config::load()?;
    let original = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
    let native_fsr = std::env::var_os("GTA6_FSR_NATIVE").is_some_and(|value| value == "1");
    let native_part = |name: &str| std::env::var_os(name).is_none_or(|value| value != "0");
    // `GTA6_RENDER_SCALE=0,5` moves the title's own dynamic-resolution floor
    // under the two-thirds it ships with: the scene is then shaded on a
    // smaller grid and the title's temporal upscaler rebuilds the 3840x2160
    // image it presents. Only the floor moves; nothing else in the frame.
    let render_floor = std::env::var("GTA6_RENDER_SCALE")
        .ok()
        .and_then(|value| value.trim().replace(',', ".").parse::<f32>().ok())
        .filter(|value| (0.25..1.0).contains(value));
    let native_fsr_options = gta6_loader::NativeFsrOptions {
        ratio: native_part("GTA6_FSR_NATIVE_RATIO"),
        render_scale: native_part("GTA6_FSR_NATIVE_SCALE"),
        pool_size: native_part("GTA6_FSR_NATIVE_POOL"),
        texture_budget: native_part("GTA6_FSR_NATIVE_TEXTURE"),
        render_floor,
    };
    let prepared =
        gta6_loader::prepare_with_native_fsr_options(&original, native_fsr, native_fsr_options)?;
    let hash = prepared.original_hash.to_hex();
    println!("build          unknown ({hash})");

    let images = cfg.cache_subdir("images")?;
    gta6_platform::modules::d3d12x::use_shader_cache(cfg.cache_subdir("shaders")?);
    let image = gta6_loader::load(&prepared, &images)?;
    // The program is mapped from the copy `load` wrote: the file's bytes
    // and their patched copy are not read again, and were held for the
    // whole run (two blocks of 114.7 MB each for the title, in
    // physical memory: run 65's memory map).
    drop(prepared);
    drop(original);
    gta6_platform::runtime::set_main_image(image.base());
    gta6_platform::runtime::set_image_path(image.base(), exe);
    println!(
        "mapped at      {:#x} (preferred {:#x})",
        image.base(),
        image.info().image_base
    );
    let resolver = HleResolver::new(if strict {
        HostPolicy::none()
    } else {
        HostPolicy::default()
    });
    let wanted = |dll: &str| title_dll(&resolver.host, dll);
    let title_dir = exe.parent().unwrap_or(Path::new("."));
    // A missing manifest leaves id 0 and no storage quota.
    let manifest =
        std::fs::read_to_string(title_dir.join("MicrosoftGame.config")).unwrap_or_default();
    let title = gta6_platform::runtime::Title::from_manifest(&manifest);
    let storage = cfg.data_subdir(&format!("{:08X}/storage", title.id))?;
    println!(
        "title          {:08X}, storage {} ({} MB)",
        title.id,
        storage.display(),
        title.storage_bytes >> 20
    );
    // The console's fixed drives: the package as `G:`, temporary files `T:`.
    gta6_platform::modules::files::mount_at('G', title_dir);
    let temp = cfg.data_subdir(&format!("{:08X}/temp", title.id))?;
    gta6_platform::modules::files::mount_at('T', &temp);
    gta6_platform::runtime::set_title(gta6_platform::runtime::Title { storage, ..title });
    gta6_platform::console::set(match console {
        Console::SeriesX => gta6_platform::console::Console::SeriesX,
        Console::SeriesS => gta6_platform::console::Console::SeriesS,
    });
    println!(
        "console        {}",
        gta6_platform::console::current().name()
    );
    let dlls = gta6_loader::load_title_dlls(image.info(), title_dir, &images, &wanted)?;
    for (name, dll) in &dlls {
        println!("title dll      {name} at {:#x}", dll.base());
        gta6_platform::runtime::set_image_path(dll.base(), &title_dir.join(name));
    }

    let policy = match unimplemented {
        Unimplemented::Trap => UnimplementedPolicy::Trap,
        Unimplemented::Zero => UnimplementedPolicy::ReturnZero,
    };
    let with_dlls = WithTitleDlls {
        inner: &resolver,
        dlls: &dlls,
    };
    let show = |name: &str, report: BindReport| {
        println!(
            "bound          {name}: {} hle, {} host, {} title, {} missing",
            report.hle,
            report.host,
            report.title,
            report.missing.len()
        );
        for m in &report.missing {
            println!("  missing      {}!{}", m.dll, m.symbol);
        }
    };
    for (name, dll) in &dlls {
        show(name, dll.bind_imports(&with_dlls, policy)?);
    }
    let exe_name = exe.file_name().unwrap_or_default().to_string_lossy();
    show(&exe_name, image.bind_imports(&with_dlls, policy)?);
    if !execute {
        println!("not executing (pass --execute to start the title)");
        return Ok(());
    }
    gta6_loader::report_crashes();
    gta6_loader::log_crashes_to(temp.with_file_name("crashes.log"));
    gta6_platform::runtime::use_console_timers();
    #[cfg(feature = "diagnostics")]
    diagnostics(&image, &cfg);
    let late = LateDlls {
        host: resolver.host.clone(),
        title_dir: title_dir.to_owned(),
        cache_dir: images,
        policy,
        mapped: std::sync::Mutex::new(dlls.clone()),
        lock: LoaderLock::default(),
    };
    gta6_platform::runtime::set_title_dll_loader(Box::new(move |file| {
        late.load(file, show).map_err(|e| format!("{e:#}"))
    }));
    // SAFETY: imports are bound; from here on we run title code.
    let main = unsafe { Arc::new(image).spawn_main(dlls)? };
    let code = main
        .join()
        .map_err(|_| anyhow::anyhow!("title main thread panicked"))??;
    println!("title exited with {code}");
    if code != 0 {
        gta6_loader::set_process_exit_status(code);
        exit_with_status(code);
    }
    Ok(())
}

/// Exit through the Windows CRT so the full title status is retained and the
/// CRT's `atexit` table runs. Rust's stable `ExitCode` accepts only a `u8` on
/// Windows, while `process::exit` skips the `detach_all` registration made by
/// the title loader.
#[cfg(windows)]
fn exit_with_status(code: u32) -> ! {
    unsafe extern "C" {
        fn exit(status: i32) -> !;
    }
    // SAFETY: `exit` accepts the status as a 32-bit C value and never returns.
    // The bit-preserving cast is required for Windows process exit statuses.
    unsafe { exit(code as i32) }
}

/// The debugging aids (README): scheduled stack dumps, watched values and
/// memory saved on a crash.
#[cfg(all(windows, feature = "diagnostics"))]
fn diagnostics(image: &gta6_loader::LoadedImage, cfg: &gta6_core::Config) {
    gta6_loader::dump_stacks_on_schedule();
    gta6_platform::modules::audio::capture::start();
    watch(image.base(), image.info().size_of_image as usize);
    // Debugging aid: `GTA6_CRASH_SAVE=<rva>:<len>,...` (hex) writes those
    // title ranges to `crash-<rva>.bin` in the cache dir on a crash.
    let size = image.info().size_of_image as usize;
    let ranges = std::env::var("GTA6_CRASH_SAVE").unwrap_or_default();
    let hex = |s: &str| usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    gta6_loader::save_on_crash(
        ranges
            .split(',')
            .filter_map(|r| r.split_once(':'))
            .filter_map(|(rva, len)| Some((hex(rva)?, hex(len)?)))
            .filter(|&(rva, len)| rva.checked_add(len).is_some_and(|end| end <= size))
            .map(|(rva, len)| {
                let file = cfg.cache_dir.join(format!("crash-{rva:x}.bin"));
                (image.base() + rva, len, file)
            })
            .collect(),
    );
}

/// Debugging aid: `GTA6_WATCH=<rva>,...` (hex) logs the u32 at each
/// title+rva whenever it changes, polled every 5 ms (an engine's state, say).
#[cfg(all(windows, feature = "diagnostics"))]
fn watch(base: usize, size: usize) {
    let Ok(list) = std::env::var("GTA6_WATCH") else {
        return;
    };
    let rvas: Vec<usize> = list
        .split(',')
        .filter_map(|r| usize::from_str_radix(r.trim().trim_start_matches("0x"), 16).ok())
        .filter(|&rva| rva + 4 <= size)
        .collect();
    std::thread::spawn(move || {
        let mut seen = vec![None; rvas.len()];
        loop {
            for (&rva, seen) in rvas.iter().zip(&mut seen) {
                // SAFETY: four bytes inside the mapped image, checked above.
                let value = unsafe { ((base + rva) as *const u32).read_volatile() };
                if *seen != Some(value) {
                    eprintln!("GTA VI: title+{rva:#x} = {value:#x}");
                    *seen = Some(value);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
}

/// DLLs the host or our runtime provide are never taken from the title,
/// except the ones named below.
#[cfg(windows)]
fn title_dll(host: &gta6_platform::HostPolicy, dll: &str) -> bool {
    !host.allows(dll)
        && (partly_ours(dll) || !gta6_platform::registry().iter().any(|m| m.serves(dll)))
}

/// Title DLLs we map even though one of our modules answers part of their
/// names, so the names we do not answer get the title's own code.
///
/// The delivered game maps the title's FidelityFX loader (the engine default
/// `GTA6_FFX_TITLE_DLL=1`): our `fsr` module answers its five entry points,
/// the two resolution queries with our own numbers and the other three by
/// forwarding to AMD's code. Those are AMD's own x64 code, and it runs on this
/// PC as an ordinary dll: its upscaler comes in behind it through our
/// `LoadLibrary`, and the console calls it makes (`xmem.dll`, `d3d12_xs.dll`,
/// the device) are answered by our runtime like every other title import.
/// `GTA6_FFX_TITLE_DLL=0` takes the loader out of the game again, and the
/// census then says `3 missing` as it did before.
#[cfg(windows)]
fn partly_ours(dll: &str) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GTA6_FFX_TITLE_DLL").is_some_and(|v| v == "1"))
        && dll.eq_ignore_ascii_case("amd_fidelityfx_loader_xbox.dll")
}

/// Title DLLs the title loads itself (`LoadLibrary`) that nothing imports,
/// e.g. The title's upscaler behind its FidelityFX loader.
#[cfg(windows)]
struct LateDlls {
    host: gta6_platform::HostPolicy,
    title_dir: std::path::PathBuf,
    cache_dir: std::path::PathBuf,
    policy: gta6_loader::UnimplementedPolicy,
    /// Every title DLL mapped so far, to bind new ones against.
    mapped: std::sync::Mutex<Vec<(String, gta6_loader::LoadedImage)>>,
    lock: LoaderLock,
}

#[cfg(windows)]
impl LateDlls {
    /// Every `LoadLibrary` of the title comes here first. Returns a title
    /// image called `file`, mapping it and the title DLLs it needs first,
    /// binding them and running their `DllMain` on the calling thread, as
    /// the Windows loader would; `None` if `file` is no title image.
    fn load(
        &self,
        file: &str,
        show: impl Fn(&str, gta6_loader::BindReport),
    ) -> Result<Option<usize>> {
        use gta6_platform::runtime::{forget_image, image_named, set_image_path};
        // Waits while another thread initialises a DLL; a `DllMain` that
        // loads another DLL re-enters.
        self.lock.hold(|| {
            if let Some(base) = image_named(file) {
                return Ok(Some(base));
            }
            let new = {
                let mut mapped = self.mapped.lock().unwrap_or_else(|e| e.into_inner());
                let wanted = |dll: &str| title_dll(&self.host, dll) && image_named(dll).is_none();
                let new =
                    gta6_loader::load_title_dll(file, &self.title_dir, &self.cache_dir, &wanted)?;
                let hle = gta6_platform::HleResolver::new(self.host.clone());
                let old = gta6_loader::WithTitleDlls {
                    inner: &hle,
                    dlls: &mapped,
                };
                let resolver = gta6_loader::WithTitleDlls {
                    inner: &old,
                    dlls: &new,
                };
                for (name, dll) in &new {
                    println!(
                        "title dll      {name} at {:#x} (loaded by the title)",
                        dll.base()
                    );
                    show(name, dll.bind_imports(&resolver, self.policy)?);
                    set_image_path(dll.base(), &self.title_dir.join(name));
                }
                // Visible before their `DllMain`s run, which may load more.
                mapped.extend(new.iter().cloned());
                new
            };
            let failed = new.iter().enumerate().find_map(|(i, (name, dll))| {
                // SAFETY: bound above, dependencies attached first.
                let attached = unsafe { dll.attach() };
                attached
                    .err()
                    .map(|e| (i, e.context(format!("attaching {name}"))))
            });
            let Some((i, error)) = failed else {
                return Ok(new.last().map(|(_, dll)| dll.base()));
            };
            // As `LoadLibrary` does when a `DllMain` fails: detach what this
            // load attached (the failed one too) and unmap all of it.
            let bases: Vec<_> = new.iter().map(|(_, d)| d.base()).collect();
            self.mapped
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|(_, d)| !bases.contains(&d.base()));
            for (_, done) in new[..=i].iter().rev() {
                // SAFETY: attached (or failing to) on this thread just now.
                unsafe { done.detach() };
            }
            for (_, dll) in new {
                forget_image(dll.base());
                // SAFETY: detached, and no title code holds it yet.
                unsafe { dll.unload() };
            }
            Err(error)
        })
    }
}

/// The Windows loader lock's shape: one thread at a time, re-entered by
/// the thread that holds it.
#[cfg(windows)]
#[derive(Default)]
struct LoaderLock {
    owner: std::sync::Mutex<(Option<std::thread::ThreadId>, usize)>,
    free: std::sync::Condvar,
}

#[cfg(windows)]
impl LoaderLock {
    fn hold<T>(&self, f: impl FnOnce() -> T) -> T {
        let me = std::thread::current().id();
        let lock = || self.owner.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut owner = lock();
            while owner.0.is_some_and(|o| o != me) {
                owner = self.free.wait(owner).unwrap_or_else(|e| e.into_inner());
            }
            *owner = (Some(me), owner.1 + 1);
        }
        let result = f();
        let mut owner = lock();
        owner.1 -= 1;
        if owner.1 == 0 {
            owner.0 = None;
            self.free.notify_one();
        }
        result
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::sync::{Arc, Mutex};

    #[test]
    fn loader_lock_is_reentrant_and_exclusive() {
        let lock = Arc::new(super::LoaderLock::default());
        assert_eq!(lock.hold(|| lock.hold(|| 7)), 7);
        let order = Arc::new(Mutex::new(Vec::new()));
        let other = lock.hold(|| {
            let (theirs, their_order) = (lock.clone(), order.clone());
            let other = std::thread::spawn(move || {
                theirs.hold(|| their_order.lock().unwrap().push(2));
            });
            std::thread::sleep(std::time::Duration::from_millis(50));
            order.lock().unwrap().push(1);
            other
        });
        other.join().unwrap();
        assert_eq!(*order.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn crt_exit_preserves_full_status_and_runs_atexit() {
        const CHILD: &str = "GTA6_EXIT_CODE_TEST_CHILD";
        const MARKER: &str = "GTA6_EXIT_CODE_TEST_MARKER";
        if std::env::var_os(CHILD).is_some() {
            unsafe extern "C" {
                fn atexit(function: extern "C" fn()) -> i32;
            }
            extern "C" fn cleanup() {
                if let Some(path) = std::env::var_os(MARKER) {
                    let _ = std::fs::write(path, "cleaned");
                }
            }
            // SAFETY: `cleanup` is a plain extern "C" function for the CRT.
            assert_eq!(unsafe { atexit(cleanup) }, 0);
            gta6_loader::set_process_exit_status(0x1234_5678);
            super::exit_with_status(0x1234_5678);
        }

        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let marker = std::env::temp_dir().join(format!("gta6-exit-test-{nonce}.txt"));
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "run::tests::crt_exit_preserves_full_status_and_runs_atexit",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(MARKER, &marker)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0x1234_5678), "{out:?}");
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "cleaned");
        let _ = std::fs::remove_file(marker);
    }
}

#[cfg(not(windows))]
pub fn run(_: &Path, _: Unimplemented, _: bool, _: bool, _: Console) -> Result<()> {
    anyhow::bail!("running titles requires Windows")
}
