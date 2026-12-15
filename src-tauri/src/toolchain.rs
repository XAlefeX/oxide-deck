use crate::models::{AppSettings, HardwareInfo};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Cria um `tokio::process::Command` silencioso sem jamais abrir janela preta de console no Windows.
pub fn silent_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Debug, Clone)]
pub struct ResolvedBinaries {
    pub ytdlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub node: Option<PathBuf>,
    pub deno: Option<PathBuf>,
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn search_winget_binary(exe_name: &str) -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    let packages_dir = PathBuf::from(local_app_data)
        .join("Microsoft")
        .join("WinGet")
        .join("Packages");
    if !packages_dir.is_dir() {
        return None;
    }

    let mut stack = vec![(packages_dir, 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case(exe_name))
                    .unwrap_or(false)
                {
                    return Some(path);
                }
            } else if path.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    None
}

fn search_python_scripts(exe_name: &str) -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    let py_root = PathBuf::from(local_app_data).join("Programs").join("Python");
    let entries = std::fs::read_dir(py_root).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join("Scripts").join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn resolve_binaries(settings: &AppSettings) -> ResolvedBinaries {
    let ytdlp = settings
        .custom_ytdlp_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| find_in_path("yt-dlp.exe"))
        .or_else(|| find_in_path("yt-dlp"))
        .or_else(|| search_python_scripts("yt-dlp.exe"))
        .or_else(|| search_winget_binary("yt-dlp.exe"))
        .unwrap_or_else(|| PathBuf::from("yt-dlp"));

    let ffmpeg = settings
        .custom_ffmpeg_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| find_in_path("ffmpeg.exe"))
        .or_else(|| find_in_path("ffmpeg"))
        .or_else(|| search_winget_binary("ffmpeg.exe"))
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));

    let ffprobe = ffmpeg
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|dir| dir.join("ffprobe.exe"))
        .filter(|p| p.is_file())
        .or_else(|| find_in_path("ffprobe.exe"))
        .or_else(|| find_in_path("ffprobe"))
        .or_else(|| search_winget_binary("ffprobe.exe"))
        .unwrap_or_else(|| PathBuf::from("ffprobe"));

    let node = find_in_path("node.exe")
        .or_else(|| find_in_path("node"))
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("Programs").join("nodejs").join("node.exe"))
                .filter(|p| p.is_file())
        })
        .or_else(|| {
            let pf = Path::new("C:\\Program Files\\nodejs\\node.exe");
            pf.is_file().then(|| pf.to_path_buf())
        });

    let deno = find_in_path("deno.exe")
        .or_else(|| find_in_path("deno"))
        .or_else(|| search_winget_binary("deno.exe"));

    ResolvedBinaries {
        ytdlp,
        ffmpeg,
        ffprobe,
        node,
        deno,
    }
}

/// Garante que `ffmpeg`, `ffprobe`, `node` e `deno` estejam no `PATH` do subprocesso `yt-dlp`
/// mesmo quando o `.exe` é iniciado direto pelo Windows Explorer.
pub fn apply_media_env(cmd: &mut Command, bins: &ResolvedBinaries) {
    let mut dirs_to_add: Vec<PathBuf> = Vec::with_capacity(6);
    for bin_opt in [
        Some(bins.ffmpeg.as_path()),
        Some(bins.ffprobe.as_path()),
        bins.node.as_deref(),
        bins.deno.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(parent) = bin_opt.parent() {
            if !parent.as_os_str().is_empty() && !dirs_to_add.iter().any(|d| d == parent) {
                dirs_to_add.push(parent.to_path_buf());
            }
        }
    }

    if let Some(existing) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&existing) {
            dirs_to_add.push(p);
        }
    }

    if let Ok(joined) = std::env::join_paths(dirs_to_add) {
        cmd.env("PATH", joined);
    }
}

/// Normaliza caminho Windows removendo prefixo UNC `\\?\` e trocando `/` por `\`.
pub fn normalize_windows_path(path: &Path) -> PathBuf {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    PathBuf::from(stripped.replace('/', r"\"))
}

#[cfg(windows)]
mod win32_shell {
    use core::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
        fn ILCreateFromPathW(psz_path: *const u16) -> *mut c_void;
        fn SHOpenFolderAndSelectItems(
            pidl_folder: *const c_void,
            cidl: u32,
            apidl: *const *const c_void,
            dw_flags: u32,
        ) -> i32;
        fn ILFree(pidl: *mut c_void);
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    }

    fn to_wide_null(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn open_with_default_app(target: &Path) -> Result<(), String> {
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let file = to_wide_null(target.as_os_str());
        // SAFETY: `op` e `file` são buffers UTF-16 terminados em nulo válidos durante a chamada Win32.
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if rc <= 32 {
            return Err(format!(
                "O Windows não pôde abrir '{}' (código ShellExecute {rc}).",
                target.display()
            ));
        }
        Ok(())
    }

    pub fn reveal_item_in_explorer(target: &Path) -> Result<(), String> {
        let wide_path = to_wide_null(target.as_os_str());
        // SAFETY: Inicializa COM na thread atual em modo apartment-threaded (S_OK ou S_FALSE são seguros)
        // e libera o ITEMIDLIST com `ILFree` logo após `SHOpenFolderAndSelectItems`.
        unsafe {
            let _ = CoInitializeEx(std::ptr::null_mut(), 0x2);
            let pidl = ILCreateFromPathW(wide_path.as_ptr());
            if pidl.is_null() {
                return Err(format!(
                    "Não foi possível localizar o item no Explorer: '{}'",
                    target.display()
                ));
            }
            let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
            ILFree(pidl);
            if hr < 0 {
                return Err(format!(
                    "Falha ao selecionar arquivo no Explorer (HRESULT 0x{hr:08X})."
                ));
            }
        }
        Ok(())
    }
    pub fn open_url_in_default_browser(url: &str) -> Result<(), String> {
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `op` e `target` são buffers UTF-16 terminados em nulo válidos durante a chamada Win32.
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if rc <= 32 {
            return Err(format!("Falha ao abrir navegador padrão (código {rc})."));
        }
        Ok(())
    }
}

pub fn shell_open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("URL inválida.".into());
    }
    #[cfg(windows)]
    {
        win32_shell::open_url_in_default_browser(url)
    }
    #[cfg(not(windows))]
    {
        Err("Suportado nativamente no Windows.".into())
    }
}

pub fn shell_open_path(path: &Path) -> Result<(), String> {
    let norm = normalize_windows_path(path);
    if !norm.exists() {
        return Err(format!("Arquivo ou pasta não encontrado: {}", norm.display()));
    }
    #[cfg(windows)]
    {
        win32_shell::open_with_default_app(&norm)
    }
    #[cfg(not(windows))]
    {
        let _ = norm;
        Err("Suportado nativamente no Windows.".into())
    }
}

pub fn shell_reveal_in_folder(path: &Path) -> Result<(), String> {
    let norm = normalize_windows_path(path);
    #[cfg(windows)]
    {
        if norm.exists() {
            if win32_shell::reveal_item_in_explorer(&norm).is_ok() {
                return Ok(());
            }
        }
        if let Some(parent) = norm.parent() {
            let parent_norm = normalize_windows_path(parent);
            if parent_norm.exists() {
                return win32_shell::open_with_default_app(&parent_norm);
            }
        }
        Err(format!("O arquivo '{}' não existe mais no disco.", norm.display()))
    }
    #[cfg(not(windows))]
    {
        let _ = norm;
        Err("Suportado nativamente no Windows.".into())
    }
}

async fn run_capture_trimmed(program: &Path, args: &[&str]) -> Option<String> {
    let output = silent_command(program).args(args).output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub async fn probe_hardware(settings: &AppSettings) -> HardwareInfo {
    let bins = resolve_binaries(settings);
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let nvidia_path = find_in_path("nvidia-smi.exe").unwrap_or_else(|| PathBuf::from("nvidia-smi"));
    let ps_path = PathBuf::from("powershell.exe");

    // Consulta universal para qualquer placa (NVIDIA, AMD Radeon, Intel Arc/Iris/UHD, Qualcomm) e qualquer CPU
    let (nvidia_raw, cim_gpu_raw, cim_cpu_raw, ytdlp_version, encoders_out, hwaccels_out) =
        tokio::join!(
            run_capture_trimmed(&nvidia_path, &["--query-gpu=name", "--format=csv,noheader"]),
            run_capture_trimmed(
                &ps_path,
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name"
                ]
            ),
            run_capture_trimmed(
                &ps_path,
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Name"
                ]
            ),
            run_capture_trimmed(&bins.ytdlp, &["--version"]),
            run_capture_trimmed(&bins.ffmpeg, &["-hide_banner", "-encoders"]),
            run_capture_trimmed(&bins.ffmpeg, &["-hide_banner", "-hwaccels"]),
        );

    let cpu_name = cim_cpu_raw
        .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
        .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok());

    // Escolhe a GPU dedicada prioritária caso o notebook/PC tenha vídeo integrado + dedicado
    let mut detected_gpus: Vec<String> = Vec::new();
    if let Some(nv) = nvidia_raw {
        for line in nv.lines() {
            let t = line.trim();
            if !t.is_empty() {
                detected_gpus.push(t.to_string());
            }
        }
    }
    if let Some(cim) = cim_gpu_raw {
        for line in cim.lines() {
            let t = line.trim();
            if !t.is_empty()
                && !t.to_ascii_lowercase().contains("microsoft basic")
                && !t.to_ascii_lowercase().contains("virtual")
                && !detected_gpus.iter().any(|g| g.eq_ignore_ascii_case(t))
            {
                detected_gpus.push(t.to_string());
            }
        }
    }

    let gpu_name = detected_gpus
        .iter()
        .find(|g| {
            let low = g.to_ascii_lowercase();
            low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx")
        })
        .or_else(|| {
            detected_gpus.iter().find(|g| {
                let low = g.to_ascii_lowercase();
                low.contains("amd") || low.contains("radeon")
            })
        })
        .or_else(|| {
            detected_gpus.iter().find(|g| {
                let low = g.to_ascii_lowercase();
                low.contains("intel") || low.contains("arc") || low.contains("iris")
            })
        })
        .or_else(|| detected_gpus.first())
        .cloned();

    let gpu_vendor = gpu_name.as_deref().map(|g| {
        let low = g.to_ascii_lowercase();
        if low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx") || low.contains("quadro") {
            "nvidia".to_string()
        } else if low.contains("amd") || low.contains("radeon") {
            "amd".to_string()
        } else if low.contains("intel") || low.contains("arc") || low.contains("iris") || low.contains("uhd") {
            "intel".to_string()
        } else {
            "generic".to_string()
        }
    });

    let encoders_text = encoders_out.as_deref().unwrap_or("");
    let hwaccels_text = hwaccels_out.as_deref().unwrap_or("");
    let ffmpeg_available = encoders_out.is_some();

    let has_nvenc_enc = encoders_text.contains("h264_nvenc");
    let has_amf_enc = encoders_text.contains("h264_amf");
    let has_qsv_enc = encoders_text.contains("h264_qsv");

    let has_nvidia_nvenc = has_nvenc_enc && gpu_vendor.as_deref() == Some("nvidia");
    let has_amd_amf = has_amf_enc && gpu_vendor.as_deref() == Some("amd");
    let has_intel_qsv = has_qsv_enc && gpu_vendor.as_deref() == Some("intel");

    let preferred_h264_encoder = if has_nvidia_nvenc {
        "h264_nvenc".to_string()
    } else if has_amd_amf {
        "h264_amf".to_string()
    } else if has_intel_qsv {
        "h264_qsv".to_string()
    } else {
        "libx264".to_string()
    };

    let has_gpu_encoder = preferred_h264_encoder != "libx264";
    let has_cuda = hwaccels_text.lines().any(|l| l.trim() == "cuda")
        && gpu_vendor.as_deref() == Some("nvidia");
    let has_hw_decode = has_cuda
        || hwaccels_text
            .lines()
            .any(|l| matches!(l.trim(), "d3d11va" | "dxva2" | "qsv"));

    HardwareInfo {
        cpu_cores,
        cpu_name,
        gpu_name,
        gpu_vendor,
        preferred_h264_encoder,
        has_gpu_encoder,
        has_hw_decode,
        has_nvidia_nvenc,
        has_cuda,
        ytdlp_version,
        ffmpeg_available,
        ytdlp_path: bins.ytdlp.to_string_lossy().into_owned(),
        ffmpeg_path: bins.ffmpeg.to_string_lossy().into_owned(),
        ffprobe_path: bins.ffprobe.to_string_lossy().into_owned(),
        node_path: bins.node.map(|p| p.to_string_lossy().into_owned()),
    }
}
