use crate::engine::EngineState;
use crate::models::{
    AppError, AppLanguage, AppSettings, BrowserSyncResult, DetectedBrowser, YouTubeAuthMode,
};
use crate::toolchain::{apply_media_env, resolve_binaries, shell_open_path, silent_command};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::Command;

pub const EVENT_AUTH_UPDATED: &str = "oxide://auth-updated";
const COOKIE_FILENAME: &str = "youtube_cookies.txt";
const TOKEN_FILENAME: &str = "bridge_token.txt";
const EXTENSION_DIR_NAME: &str = "OxideDeck-Sync-Extension";
const LOGIN_WINDOW_LABEL: &str = "youtube-login";
const EXTENSION_ICON_BYTES: &[u8] = include_bytes!("../icons/128x128.png");

pub fn app_cookie_file_path(config_dir: &Path) -> PathBuf {
    config_dir.join(COOKIE_FILENAME)
}

pub fn extension_dir_path(config_dir: &Path) -> PathBuf {
    config_dir.join(EXTENSION_DIR_NAME)
}

pub fn is_cookie_content_authenticated(content: &str) -> bool {
    (content.contains("youtube.com") || content.contains("google.com"))
        && (content.contains("\tSID\t")
            || content.contains("\t__Secure-3PSID\t")
            || content.contains("\t__Secure-1PSID\t")
            || content.contains("\tSAPISID\t")
            || content.contains("\tLOGIN_INFO\t"))
}

pub fn has_valid_saved_youtube_cookies(config_dir: &Path) -> bool {
    let p = app_cookie_file_path(config_dir);
    let Ok(content) = std::fs::read_to_string(p) else {
        return false;
    };
    is_cookie_content_authenticated(&content)
}

pub fn browser_display_name(id: &str) -> &'static str {
    match id {
        "brave" => "Brave",
        "chrome" => "Google Chrome",
        "firefox" => "Mozilla Firefox",
        "edge" => "Microsoft Edge",
        "opera" => "Opera",
        "vivaldi" => "Vivaldi",
        _ => "Microsoft Edge",
    }
}

fn check_browser_installed(id: &str) -> bool {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);

    let exists_any = |paths: &[Option<PathBuf>]| -> bool {
        paths
            .iter()
            .flatten()
            .any(|p| p.is_dir() || p.is_file())
    };

    match id {
        "brave" => exists_any(&[
            local
                .as_ref()
                .map(|p| p.join("BraveSoftware").join("Brave-Browser").join("User Data")),
            pf.as_ref().map(|p| {
                p.join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("Application")
                    .join("brave.exe")
            }),
        ]),
        "chrome" => exists_any(&[
            local
                .as_ref()
                .map(|p| p.join("Google").join("Chrome").join("User Data")),
            pf.as_ref()
                .map(|p| p.join("Google").join("Chrome").join("Application").join("chrome.exe")),
        ]),
        "firefox" => exists_any(&[
            roaming
                .as_ref()
                .map(|p| p.join("Mozilla").join("Firefox").join("Profiles")),
            pf.as_ref()
                .map(|p| p.join("Mozilla Firefox").join("firefox.exe")),
        ]),
        "edge" => exists_any(&[
            local
                .as_ref()
                .map(|p| p.join("Microsoft").join("Edge").join("User Data")),
            pf86.as_ref()
                .map(|p| p.join("Microsoft").join("Edge").join("Application").join("msedge.exe")),
        ]),
        "opera" => exists_any(&[
            roaming
                .as_ref()
                .map(|p| p.join("Opera Software").join("Opera Stable")),
            roaming
                .as_ref()
                .map(|p| p.join("Opera Software").join("Opera GX Stable")),
        ]),
        "vivaldi" => exists_any(&[local
            .as_ref()
            .map(|p| p.join("Vivaldi").join("User Data"))]),
        _ => false,
    }
}

/// Detecta o navegador padrão do Windows via registro `UserChoice` do protocolo `https`.
pub async fn detect_default_browser_id() -> Option<String> {
    let out = silent_command("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ])
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    if text.contains("brave") {
        Some("brave".into())
    } else if text.contains("chrome") {
        Some("chrome".into())
    } else if text.contains("firefox") {
        Some("firefox".into())
    } else if text.contains("msedge") || text.contains("edge") {
        Some("edge".into())
    } else if text.contains("opera") {
        Some("opera".into())
    } else if text.contains("vivaldi") {
        Some("vivaldi".into())
    } else {
        None
    }
}

pub async fn detect_system_browsers() -> Vec<DetectedBrowser> {
    let default_id = detect_default_browser_id().await;
    let catalog = ["brave", "chrome", "firefox", "edge", "opera", "vivaldi"];

    let mut list: Vec<DetectedBrowser> = catalog
        .iter()
        .map(|&id| {
            let is_def = default_id.as_deref() == Some(id);
            let installed = is_def || check_browser_installed(id);
            DetectedBrowser {
                id: id.to_string(),
                name: browser_display_name(id).to_string(),
                is_default: is_def,
                installed,
                supports_direct_sync: id == "firefox",
            }
        })
        .collect();

    list.sort_by_key(|b| (!b.is_default, !b.installed));
    list
}

/// Injeta argumentos de autenticação (`--cookies` ou `--cookies-from-browser`) no `yt-dlp`.
pub fn apply_youtube_auth_args(cmd: &mut Command, settings: &AppSettings, config_dir: &Path) {
    match settings.youtube_auth_mode {
        YouTubeAuthMode::None => {}
        YouTubeAuthMode::AppLogin => {
            let cookie_path = app_cookie_file_path(config_dir);
            if cookie_path.is_file() {
                cmd.arg("--cookies").arg(cookie_path);
            }
        }
        YouTubeAuthMode::BrowserCookies => {
            let cookie_path = app_cookie_file_path(config_dir);
            if cookie_path.is_file() && has_valid_saved_youtube_cookies(config_dir) {
                cmd.arg("--cookies").arg(cookie_path);
                return;
            }
            let raw = settings.browser_cookies_source.trim();
            let browser = if raw.is_empty() || raw == "default" {
                "firefox"
            } else {
                raw
            };
            cmd.arg("--cookies-from-browser").arg(browser);
        }
        YouTubeAuthMode::CookieFile => {
            if let Some(custom) = &settings.custom_cookies_file {
                let p = PathBuf::from(custom);
                if p.is_file() {
                    cmd.arg("--cookies").arg(p);
                }
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct JsonCookieInput {
    domain: Option<String>,
    host: Option<String>,
    path: Option<String>,
    secure: Option<bool>,
    #[serde(rename = "httpOnly")]
    http_only: Option<bool>,
    #[serde(rename = "expirationDate")]
    expiration_date: Option<f64>,
    expires: Option<Value>,
    name: Option<String>,
    value: Option<String>,
}

fn is_allowed_youtube_domain(dom: &str) -> bool {
    let low = dom.trim().trim_start_matches('.').to_ascii_lowercase();
    low == "youtube.com"
        || low.ends_with(".youtube.com")
        || low == "google.com"
        || low.ends_with(".google.com")
        || low == "googlevideo.com"
        || low.ends_with(".googlevideo.com")
        || low == "youtu.be"
}

fn format_netscape_line(
    domain_raw: &str,
    path_raw: &str,
    secure: bool,
    expires: i64,
    name: &str,
    value: &str,
) -> Option<String> {
    let dom = domain_raw.trim();
    if dom.is_empty() || name.trim().is_empty() || !is_allowed_youtube_domain(dom) {
        return None;
    }
    let clean_name = name.replace(['\t', '\r', '\n'], "");
    let clean_val = value.replace(['\t', '\r', '\n'], "");
    let path = if path_raw.trim().is_empty() {
        "/"
    } else {
        path_raw.trim()
    };
    let include_sub = if dom.starts_with('.') { "TRUE" } else { "FALSE" };
    let sec_flag = if secure { "TRUE" } else { "FALSE" };
    let exp = if expires > 0 {
        expires
    } else {
        chrono::Utc::now().timestamp() + 31_536_000
    };
    Some(format!(
        "{dom}\t{include_sub}\t{path}\t{sec_flag}\t{exp}\t{clean_name}\t{clean_val}"
    ))
}

/// Converte cookies recebidos em formato Netscape TSV OU JSON (Cookie-Editor / Extensão Chromium)
/// para Netscape `cookies.txt` padronizado aceito pelo `yt-dlp`.
pub fn normalize_youtube_cookies_input(raw: &str) -> String {
    let trimmed_all = raw.trim();
    let default_exp = chrono::Utc::now().timestamp() + 31_536_000;
    let mut rows: Vec<String> = Vec::with_capacity(64);
    let mut seen: HashSet<(String, String, String)> = HashSet::new();

    if trimmed_all.starts_with('[') || trimmed_all.starts_with('{') {
        let parsed_vec: Option<Vec<JsonCookieInput>> =
            if let Ok(arr) = serde_json::from_str::<Vec<JsonCookieInput>>(trimmed_all) {
                Some(arr)
            } else if let Ok(obj) = serde_json::from_str::<Value>(trimmed_all) {
                obj.get("cookies")
                    .and_then(|c| serde_json::from_value::<Vec<JsonCookieInput>>(c.clone()).ok())
            } else {
                None
            };

        if let Some(items) = parsed_vec {
            for item in items {
                let dom = item
                    .domain
                    .as_deref()
                    .or(item.host.as_deref())
                    .unwrap_or("")
                    .trim();
                let name = item.name.as_deref().unwrap_or("");
                let value = item.value.as_deref().unwrap_or("");
                let path = item.path.as_deref().unwrap_or("/");
                let secure = item.secure.unwrap_or(false);
                let _ = item.http_only;
                let exp = item
                    .expiration_date
                    .map(|f| f as i64)
                    .or_else(|| item.expires.as_ref().and_then(|v| v.as_f64().map(|f| f as i64)))
                    .filter(|&e| e > 0)
                    .unwrap_or(default_exp);

                if let Some(line) = format_netscape_line(dom, path, secure, exp, name, value) {
                    let key = (dom.to_string(), path.to_string(), name.to_string());
                    if seen.insert(key) {
                        rows.push(line);
                    }
                }
            }
        }
    } else {
        for raw_line in trimmed_all.lines() {
            let mut line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(stripped) = line.strip_prefix("#HttpOnly_") {
                line = stripped;
            } else if line.starts_with('#') {
                continue;
            }

            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 7 {
                let dom = cols[0].trim();
                let path = cols[2].trim();
                let secure = cols[3].trim().eq_ignore_ascii_case("TRUE");
                let exp = cols[4].trim().parse::<i64>().unwrap_or(default_exp);
                let name = cols[5];
                let value = cols[6];
                if let Some(formatted) = format_netscape_line(dom, path, secure, exp, name, value) {
                    let key = (dom.to_string(), path.to_string(), name.to_string());
                    if seen.insert(key) {
                        rows.push(formatted);
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(rows.len() + 3);
    out.push("# Netscape HTTP Cookie File".to_string());
    out.push("# Sincronizado pelo Oxide Deck".to_string());
    out.push(String::new());
    out.extend(rows);
    out.join("\n")
}

async fn save_authenticated_cookies_and_emit(
    app: &AppHandle,
    engine: &EngineState,
    netscape_content: String,
    source_browser_id: Option<&str>,
) -> Result<AppSettings, AppError> {
    let final_cookie_path = app_cookie_file_path(&engine.0.config_dir);
    tokio::fs::write(&final_cookie_path, netscape_content)
        .await
        .map_err(|e| AppError::Operation(format!("Falha ao salvar cookies: {e}")))?;

    let updated_settings = {
        let mut s = engine.0.settings.write().await;
        s.youtube_auth_mode = YouTubeAuthMode::AppLogin;
        if let Some(bid) = source_browser_id {
            s.browser_cookies_source = bid.to_string();
        }
        s.youtube_account_connected = true;
        s.clone()
    };

    let settings_path = engine.0.config_dir.join("settings.json");
    if let Ok(bytes) = serde_json::to_vec_pretty(&updated_settings) {
        let _ = tokio::fs::write(&settings_path, bytes).await;
    }

    let _ = app.emit(EVENT_AUTH_UPDATED, &updated_settings);
    Ok(updated_settings)
}

async fn persist_companion_extension_files(config_dir: &Path, port: u16, token: &str) -> PathBuf {
    let ext_dir = extension_dir_path(config_dir);
    let _ = tokio::fs::create_dir_all(&ext_dir).await;

    let manifest = r#"{
  "manifest_version": 3,
  "name": "Oxide Deck YouTube Sync",
  "version": "2.1.0",
  "description": "Sincroniza sua conta YouTube já logada no Brave, Chrome ou Edge com o Oxide Deck em 1 clique.",
  "icons": {
    "128": "icon128.png"
  },
  "permissions": ["cookies"],
  "host_permissions": [
    "https://*.youtube.com/*",
    "https://*.google.com/*",
    "http://127.0.0.1/*"
  ],
  "action": {
    "default_popup": "popup.html",
    "default_title": "Oxide Deck YouTube Sync"
  }
}"#;

    let popup_html = r#"<!doctype html>
<html lang="pt-BR">
<head>
  <meta charset="utf-8" />
  <style>
    body {
      width: 310px;
      margin: 0;
      padding: 16px;
      background: #0d1017;
      color: #f4f6fa;
      font-family: "Segoe UI", system-ui, sans-serif;
    }
    .brand {
      display: flex;
      align-items: center;
      gap: 10px;
      margin-bottom: 12px;
    }
    .brand img {
      width: 28px;
      height: 28px;
      border-radius: 6px;
    }
    h1 {
      font-size: 14px;
      margin: 0;
      font-weight: 700;
    }
    p {
      font-size: 12px;
      color: #9ba5b8;
      margin: 0 0 14px;
      line-height: 1.45;
    }
    button {
      width: 100%;
      padding: 10px 14px;
      border: 0;
      border-radius: 8px;
      background: linear-gradient(135deg, #f4602c, #d94a18);
      color: #ffffff;
      font-size: 13px;
      font-weight: 700;
      cursor: pointer;
    }
    button:disabled {
      opacity: 0.6;
      cursor: wait;
    }
    #status {
      margin-top: 12px;
      font-size: 12px;
      line-height: 1.4;
      padding: 9px 10px;
      border-radius: 7px;
      display: none;
    }
    #status.ok {
      display: block;
      background: rgba(34, 197, 94, 0.14);
      border: 1px solid rgba(34, 197, 94, 0.4);
      color: #86efac;
    }
    #status.err {
      display: block;
      background: rgba(239, 68, 68, 0.14);
      border: 1px solid rgba(239, 68, 68, 0.4);
      color: #fecaca;
    }
  </style>
</head>
<body>
  <div class="brand">
    <img src="icon128.png" alt="Oxide Deck" />
    <div>
      <h1>Oxide Deck Sync</h1>
    </div>
  </div>
  <p>Envia sua sessão atual do YouTube direto para o Oxide Deck sem fechar o navegador e sem digitar senha.</p>
  <button id="syncBtn">Sincronizar Conta YouTube</button>
  <div id="status"></div>
  <script src="popup.js"></script>
</body>
</html>"#;

    let popup_js = format!(
        r#"const BRIDGE_URL = "http://127.0.0.1:{port}/sync-cookies";
const BRIDGE_TOKEN = "{token}";

const btn = document.getElementById("syncBtn");
const statusEl = document.getElementById("status");

function showStatus(ok, text) {{
  statusEl.className = ok ? "ok" : "err";
  statusEl.textContent = text;
}}

btn.addEventListener("click", async () => {{
  btn.disabled = true;
  showStatus(true, "Lendo sessão do YouTube...");
  try {{
    const [ytCookies, googleCookies] = await Promise.all([
      chrome.cookies.getAll({{ domain: "youtube.com" }}),
      chrome.cookies.getAll({{ domain: "google.com" }}),
    ]);
    const all = [...ytCookies, ...googleCookies];
    const hasAuth = all.some(
      (c) =>
        ["__Secure-3PSID", "__Secure-1PSID", "SAPISID", "LOGIN_INFO", "SID"].includes(c.name) &&
        c.value
    );
    if (!hasAuth) {{
      showStatus(false, "Você não está logado no YouTube neste perfil do navegador. Entre em youtube.com primeiro.");
      btn.disabled = false;
      return;
    }}

    const resp = await fetch(BRIDGE_URL, {{
      method: "POST",
      headers: {{
        "Content-Type": "application/json",
        "X-Oxide-Token": BRIDGE_TOKEN,
      }},
      body: JSON.stringify({{ cookies: all }}),
    }});

    if (!resp.ok) {{
      const txt = await resp.text();
      throw new Error(txt || "HTTP " + resp.status);
    }}

    showStatus(true, "Conta sincronizada com sucesso! Pode fechar este menu e voltar ao Oxide Deck.");
  }} catch (err) {{
    showStatus(
      false,
      "Não foi possível conectar ao Oxide Deck aberto (" + (err && err.message ? err.message : err) + "). Verifique se o Oxide Deck está aberto."
    );
  }} finally {{
    btn.disabled = false;
  }}
}});"#
    );

    let _ = tokio::fs::write(ext_dir.join("manifest.json"), manifest).await;
    let _ = tokio::fs::write(ext_dir.join("popup.html"), popup_html).await;
    let _ = tokio::fs::write(ext_dir.join("popup.js"), popup_js).await;
    let _ = tokio::fs::write(ext_dir.join("icon128.png"), EXTENSION_ICON_BYTES).await;

    ext_dir
}

/// Inicia o servidor local estrito em `127.0.0.1` para receber cookies diretamente da extensão
/// oficial `Oxide Deck Sync` rodando no Brave/Chrome/Edge sem precisar fechar o navegador.
pub async fn start_cookie_bridge(app: AppHandle, engine: EngineState) {
    let token_path = engine.0.config_dir.join(TOKEN_FILENAME);
    let token = match tokio::fs::read_to_string(&token_path).await {
        Ok(t) if t.trim().len() >= 16 => t.trim().to_string(),
        _ => {
            let fresh = uuid::Uuid::new_v4().to_string();
            let _ = tokio::fs::write(&token_path, &fresh).await;
            fresh
        }
    };

    let mut bound: Option<(TcpListener, u16)> = None;
    for port in 47821..=47835 {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await {
            bound = Some((listener, port));
            break;
        }
    }
    let Some((listener, port)) = bound else {
        return;
    };

    persist_companion_extension_files(&engine.0.config_dir, port, &token).await;

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _addr)) = listener.accept().await else {
                break;
            };
            let app_c = app.clone();
            let engine_c = engine.clone();
            let expected_tok = token.clone();

            tokio::spawn(async move {
                let mut buf = Vec::with_capacity(65_536);
                let mut tmp = [0u8; 8192];
                let mut header_end: Option<usize> = None;
                let mut content_len: usize = 0;

                loop {
                    let read_res =
                        tokio::time::timeout(Duration::from_secs(4), socket.read(&mut tmp)).await;
                    let Ok(Ok(n)) = read_res else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.len() > 2 * 1024 * 1024 {
                        return;
                    }
                    if header_end.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse::<usize>().unwrap_or(0);
                                    }
                                }
                            }
                        }
                    }
                    if let Some(he) = header_end {
                        if buf.len() >= he + content_len {
                            break;
                        }
                    }
                }

                let Some(he) = header_end else {
                    return;
                };
                let headers = String::from_utf8_lossy(&buf[..he]).to_string();
                let first_line = headers.lines().next().unwrap_or("");

                let cors_hdrs = "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, X-Oxide-Token\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nConnection: close\r\n";

                if first_line.starts_with("OPTIONS ") {
                    let resp = format!("HTTP/1.1 204 No Content\r\n{cors_hdrs}\r\n");
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("GET /status") {
                    let body = r#"{"app":"Oxide Deck","ready":true}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_hdrs}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if !first_line.starts_with("POST /sync-cookies") {
                    let resp = format!("HTTP/1.1 404 Not Found\r\n{cors_hdrs}Content-Length: 0\r\n\r\n");
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let sent_token = headers
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.trim()
                            .eq_ignore_ascii_case("x-oxide-token")
                            .then(|| v.trim())
                    })
                    .unwrap_or("");

                if sent_token != expected_tok {
                    let body = "Invalid Oxide bridge token";
                    let resp = format!(
                        "HTTP/1.1 403 Forbidden\r\n{cors_hdrs}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let body_end = (he + content_len).min(buf.len());
                let body_str = String::from_utf8_lossy(&buf[he..body_end]);
                let normalized = normalize_youtube_cookies_input(&body_str);

                if !is_cookie_content_authenticated(&normalized) {
                    let body = "No valid YouTube login cookies found";
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\n{cors_hdrs}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if let Err(err) =
                    save_authenticated_cookies_and_emit(&app_c, &engine_c, normalized, None).await
                {
                    let msg = err.to_string();
                    let resp = format!(
                        "HTTP/1.1 500 Internal Server Error\r\n{cors_hdrs}Content-Length: {}\r\n\r\n{msg}",
                        msg.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let ok_body = r#"{"ok":true}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_hdrs}Content-Length: {}\r\n\r\n{ok_body}",
                    ok_body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });
}

pub async fn open_companion_extension_folder(engine: &EngineState) -> Result<String, AppError> {
    let ext_dir = extension_dir_path(&engine.0.config_dir);
    if !ext_dir.join("manifest.json").is_file() {
        let token = tokio::fs::read_to_string(engine.0.config_dir.join(TOKEN_FILENAME))
            .await
            .unwrap_or_else(|_| uuid::Uuid::new_v4().to_string());
        persist_companion_extension_files(&engine.0.config_dir, 47821, token.trim()).await;
    }
    shell_open_path(&ext_dir).map_err(AppError::Operation)?;
    Ok(ext_dir.to_string_lossy().into_owned())
}

/// Procura automaticamente na pasta Downloads do Windows por qualquer arquivo `*cookie*.txt`
/// (exportado por extensões como "Get cookies.txt LOCALLY") salvo recentemente e conecta na hora.
pub async fn scan_downloads_for_cookies(
    app: &AppHandle,
    engine: &EngineState,
) -> Result<BrowserSyncResult, AppError> {
    let current_settings = engine.0.settings.read().await.clone();
    let lang = current_settings.language;

    let Some(dl_dir) = dirs::download_dir() else {
        return Ok(BrowserSyncResult {
            connected: false,
            browser_id: "downloads".into(),
            browser_name: "Downloads".into(),
            locked_by_running_browser: false,
            dpapi_app_bound: false,
            message: if lang.is_en() {
                "Could not locate your Windows Downloads folder.".into()
            } else {
                "Não foi possível localizar a pasta Downloads do Windows.".into()
            },
            settings: current_settings,
        });
    };

    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&dl_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if name.ends_with(".txt") && (name.contains("cookie") || name.contains("youtube")) {
                if let Ok(meta) = entry.metadata().await {
                    let mod_t = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                    candidates.push((mod_t, p));
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, path) in candidates.into_iter().take(12) {
        if let Ok(raw) = tokio::fs::read_to_string(&path).await {
            let normalized = normalize_youtube_cookies_input(&raw);
            if is_cookie_content_authenticated(&normalized) {
                let updated =
                    save_authenticated_cookies_and_emit(app, engine, normalized, None).await?;
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("cookies.txt");
                let msg = if lang.is_en() {
                    format!("Connected automatically using \"{fname}\" from Downloads!")
                } else {
                    format!("Conta conectada automaticamente usando \"{fname}\" da pasta Downloads!")
                };
                return Ok(BrowserSyncResult {
                    connected: true,
                    browser_id: "downloads".into(),
                    browser_name: "Downloads".into(),
                    locked_by_running_browser: false,
                    dpapi_app_bound: false,
                    message: msg,
                    settings: updated,
                });
            }
        }
    }

    let msg = if lang.is_en() {
        "No YouTube cookies.txt file was found in Downloads. Export one with 'Get cookies.txt LOCALLY' or use Oxide Deck Sync Extension above.".into()
    } else {
        "Nenhum cookies.txt válido do YouTube foi encontrado na pasta Downloads. Exporte usando a extensão no seu navegador e clique novamente.".into()
    };

    Ok(BrowserSyncResult {
        connected: false,
        browser_id: "downloads".into(),
        browser_name: "Downloads".into(),
        locked_by_running_browser: false,
        dpapi_app_bound: false,
        message: msg,
        settings: current_settings,
    })
}

/// Tenta sincronizar do navegador escolhido (para Firefox funciona direto; para Chrome/Brave/Edge no Windows 11,
/// diagnostica honestamente quando o App-Bound Encryption v20 impede descriptografia externa e orienta para a Extensão 1-Clique).
pub async fn sync_cookies_from_browser(
    app: &AppHandle,
    engine: &EngineState,
    requested_browser: &str,
) -> Result<BrowserSyncResult, AppError> {
    let current_settings = engine.0.settings.read().await.clone();
    let lang = current_settings.language;

    let resolved_id = if requested_browser.trim().is_empty()
        || requested_browser.trim().eq_ignore_ascii_case("default")
    {
        detect_default_browser_id()
            .await
            .unwrap_or_else(|| "brave".to_string())
    } else {
        requested_browser.trim().to_ascii_lowercase()
    };

    let b_name = browser_display_name(&resolved_id).to_string();
    let bins = resolve_binaries(&current_settings);
    let temp_cookie = engine
        .0
        .config_dir
        .join(format!("sync_tmp_{resolved_id}.txt"));
    let _ = tokio::fs::remove_file(&temp_cookie).await;

    let mut cmd = silent_command(&bins.ytdlp);
    apply_media_env(&mut cmd, &bins);
    cmd.args([
        "--cookies-from-browser",
        &resolved_id,
        "--cookies",
        &temp_cookie.to_string_lossy(),
        "--skip-download",
        "--playlist-items",
        "0",
        "--no-warnings",
        "https://www.youtube.com",
    ]);

    let output = tokio::time::timeout(Duration::from_secs(20), cmd.output())
        .await
        .map_err(|_| {
            AppError::Operation(if lang.is_en() {
                format!("Timed out reading cookies from {b_name}.")
            } else {
                format!("Tempo esgotado ao ler sessão do {b_name}.")
            })
        })?
        .map_err(|e| AppError::Operation(format!("yt-dlp error: {e}")))?;

    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let exported_raw = tokio::fs::read_to_string(&temp_cookie)
        .await
        .unwrap_or_default();
    let _ = tokio::fs::remove_file(&temp_cookie).await;

    let is_dpapi_v20 = stderr.contains("Failed to decrypt with DPAPI");
    let is_locked = stderr.contains("Could not copy Chrome cookie database")
        || stderr.contains("Permission denied");

    if is_dpapi_v20 && exported_raw.is_empty() {
        let msg = if lang.is_en() {
            format!(
                "Windows 11 + {b_name} protects cookies with App-Bound Encryption (v20), so closing the browser doesn't unlock external reading. Keep {b_name} OPEN and use the 1-Click Extension Sync card above (takes 10 seconds and never asks for your password)."
            )
        } else {
            format!(
                "O Windows 11 + {b_name} agora usa criptografia App-Bound (v20) nos cookies — por isso fechar o navegador não adianta. Deixe o {b_name} ABERTO mesmo e clique no card 'Sincronizar com Navegador Aberto' acima (leva 10 segundos e não pede senha)."
            )
        };
        return Ok(BrowserSyncResult {
            connected: false,
            browser_id: resolved_id,
            browser_name: b_name,
            locked_by_running_browser: false,
            dpapi_app_bound: true,
            message: msg,
            settings: current_settings,
        });
    }

    if is_locked && exported_raw.is_empty() {
        let msg = if lang.is_en() {
            format!(
                "{b_name} is open (or running in the system tray). Don't even close it — use the 1-Click Extension Sync card above while {b_name} stays open!"
            )
        } else {
            format!(
                "O {b_name} está em execução no Windows (ou em 2º plano na bandeja). Você nem precisa fechá-lo: use o card 'Sincronizar com Navegador Aberto' acima!"
            )
        };
        return Ok(BrowserSyncResult {
            connected: false,
            browser_id: resolved_id,
            browser_name: b_name,
            locked_by_running_browser: true,
            dpapi_app_bound: true,
            message: msg,
            settings: current_settings,
        });
    }

    let normalized = normalize_youtube_cookies_input(&exported_raw);
    if !is_cookie_content_authenticated(&normalized) {
        let msg = if lang.is_en() {
            format!(
                "No signed-in YouTube session was read directly from {b_name}. Keep {b_name} open and use the 1-Click Extension Sync card above."
            )
        } else {
            format!(
                "Não foi possível ler uma conta logada diretamente do {b_name}. Mantenha o {b_name} aberto e use o card 'Sincronizar com Navegador Aberto' acima."
            )
        };
        let is_dpapi_browser = resolved_id != "firefox";
        return Ok(BrowserSyncResult {
            connected: false,
            browser_id: resolved_id,
            browser_name: b_name,
            locked_by_running_browser: false,
            dpapi_app_bound: is_dpapi_browser,
            message: msg,
            settings: current_settings,
        });
    }

    let updated_settings =
        save_authenticated_cookies_and_emit(app, engine, normalized, Some(&resolved_id)).await?;

    let ok_msg = if lang.is_en() {
        format!("YouTube account synced directly from {b_name}!")
    } else {
        format!("Conta do YouTube sincronizada diretamente do {b_name}!")
    };

    Ok(BrowserSyncResult {
        connected: true,
        browser_id: resolved_id,
        browser_name: b_name,
        locked_by_running_browser: false,
        dpapi_app_bound: false,
        message: ok_msg,
        settings: updated_settings,
    })
}

/// Importa cookies no formato Netscape ou JSON colados da área de transferência.
pub async fn import_cookies_from_text(
    app: &AppHandle,
    engine: &EngineState,
    raw_text: &str,
) -> Result<BrowserSyncResult, AppError> {
    let current_settings = engine.0.settings.read().await.clone();
    let lang = current_settings.language;
    let normalized = normalize_youtube_cookies_input(raw_text);

    if !is_cookie_content_authenticated(&normalized) {
        let msg = if lang.is_en() {
            "The pasted text does not contain valid YouTube login cookies (Netscape .txt or JSON).".into()
        } else {
            "O texto colado não contém cookies de login válidos do YouTube (formato Netscape .txt ou JSON).".into()
        };
        return Ok(BrowserSyncResult {
            connected: false,
            browser_id: "clipboard".into(),
            browser_name: "Clipboard".into(),
            locked_by_running_browser: false,
            dpapi_app_bound: false,
            message: msg,
            settings: current_settings,
        });
    }

    let updated_settings =
        save_authenticated_cookies_and_emit(app, engine, normalized, None).await?;

    let msg = if lang.is_en() {
        "YouTube account connected from pasted cookies!".to_string()
    } else {
        "Conta do YouTube conectada pelos cookies colados!".to_string()
    };

    Ok(BrowserSyncResult {
        connected: true,
        browser_id: "clipboard".into(),
        browser_name: "Clipboard".into(),
        locked_by_running_browser: false,
        dpapi_app_bound: false,
        message: msg,
        settings: updated_settings,
    })
}

/// Abre janela WebView2 para login no YouTube com User-Agent desktop limpo e captura cookies corretamente.
pub async fn open_youtube_login_popup(
    app: AppHandle,
    engine: EngineState,
) -> Result<(), AppError> {
    if let Some(existing) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = existing.set_focus();
        return Ok(());
    }

    let lang = engine.0.settings.read().await.language;
    let title = if lang.is_en() {
        "Sign in to YouTube — Oxide Deck"
    } else {
        "Conectar Conta YouTube — Oxide Deck"
    };

    let login_url: url::Url =
        "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F"
            .parse()
            .map_err(|e| AppError::Operation(format!("Invalid login URL: {e}")))?;

    let win = WebviewWindowBuilder::new(&app, LOGIN_WINDOW_LABEL, WebviewUrl::External(login_url))
        .title(title)
        .inner_size(520.0, 690.0)
        .resizable(true)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36 Edg/134.0.0.0")
        .center()
        .build()
        .map_err(|e| AppError::Operation(format!("Failed to open login window: {e}")))?;

    tokio::spawn(async move {
        let yt_url: Option<url::Url> = "https://www.youtube.com".parse().ok();
        let google_url: Option<url::Url> = "https://www.google.com".parse().ok();
        let accounts_url: Option<url::Url> = "https://accounts.google.com".parse().ok();

        loop {
            tokio::time::sleep(Duration::from_millis(900)).await;

            if app.get_webview_window(LOGIN_WINDOW_LABEL).is_none() {
                break;
            }

            let mut all_cookies = Vec::new();
            if let Ok(c_all) = win.cookies() {
                all_cookies.extend(c_all);
            }
            for u in [&yt_url, &google_url, &accounts_url].into_iter().flatten() {
                if let Ok(c) = win.cookies_for_url(u.clone()) {
                    all_cookies.extend(c);
                }
            }

            let is_logged_in = all_cookies.iter().any(|c| {
                let dom = c.domain().unwrap_or("");
                let name = c.name();
                (dom.contains("youtube.com") || dom.contains("google.com"))
                    && matches!(
                        name,
                        "__Secure-3PSID" | "__Secure-1PSID" | "SAPISID" | "LOGIN_INFO" | "SID"
                    )
                    && !c.value().is_empty()
            }) && all_cookies
                .iter()
                .any(|c| c.domain().unwrap_or("").contains("youtube.com"));

            if is_logged_in {
                let default_exp = chrono::Utc::now().timestamp() + 31_536_000;
                let mut seen = HashSet::new();
                let mut lines = Vec::with_capacity(all_cookies.len() + 4);
                lines.push("# Netscape HTTP Cookie File".to_string());
                lines.push("# Gerado automaticamente pelo Oxide Deck".to_string());
                lines.push(String::new());

                for c in &all_cookies {
                    let dom = c.domain().unwrap_or(".youtube.com").trim();
                    let path = c.path().unwrap_or("/");
                    let secure = c.secure().unwrap_or(false);
                    if let Some(line) =
                        format_netscape_line(dom, path, secure, default_exp, c.name(), c.value())
                    {
                        let key = (dom.to_string(), path.to_string(), c.name().to_string());
                        if seen.insert(key) {
                            lines.push(line);
                        }
                    }
                }

                let joined = lines.join("\n");
                if is_cookie_content_authenticated(&joined) {
                    if save_authenticated_cookies_and_emit(&app, &engine, joined, None)
                        .await
                        .is_ok()
                    {
                        let _ = win.close();
                        break;
                    }
                }
            }
        }
    });

    Ok(())
}

pub async fn disconnect_youtube_account(
    app: &AppHandle,
    engine: &EngineState,
) -> Result<AppSettings, AppError> {
    if let Some(win) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = win.clear_all_browsing_data();
        let _ = win.close();
    }

    let cookie_file = app_cookie_file_path(&engine.0.config_dir);
    let _ = tokio::fs::remove_file(&cookie_file).await;

    let updated = {
        let mut s = engine.0.settings.write().await;
        s.youtube_auth_mode = YouTubeAuthMode::None;
        s.youtube_account_connected = false;
        s.clone()
    };

    let settings_path = engine.0.config_dir.join("settings.json");
    if let Ok(bytes) = serde_json::to_vec_pretty(&updated) {
        let _ = tokio::fs::write(&settings_path, bytes).await;
    }

    let _ = app.emit(EVENT_AUTH_UPDATED, &updated);
    let _ = AppLanguage::PtBr;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_json_and_netscape_cookies_preserving_subdomain_flag() {
        let json_payload = r#"{
            "cookies": [
                {"domain": ".youtube.com", "path": "/", "secure": true, "name": "LOGIN_INFO", "value": "abc123"},
                {"domain": "www.youtube.com", "path": "/", "secure": true, "name": "PREF", "value": "tz=America.Sao_Paulo"},
                {"domain": ".google.com", "path": "/", "secure": true, "name": "__Secure-3PSID", "value": "xyz789"},
                {"domain": ".example.com", "path": "/", "secure": false, "name": "IGNORE_ME", "value": "nope"}
            ]
        }"#;
        let netscape = normalize_youtube_cookies_input(json_payload);
        assert!(is_cookie_content_authenticated(&netscape));
        assert!(netscape.contains(".youtube.com\tTRUE\t/\tTRUE\t"));
        assert!(netscape.contains("www.youtube.com\tFALSE\t/\tTRUE\t"));
        assert!(!netscape.contains("example.com"));
    }

    #[test]
    fn normalizes_httponly_netscape_lines() {
        let raw = "# Netscape HTTP Cookie File\n#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1800000000\t__Secure-3PSID\tsecretval\n";
        let normalized = normalize_youtube_cookies_input(raw);
        assert!(is_cookie_content_authenticated(&normalized));
        assert!(normalized.contains(".youtube.com\tTRUE\t/\tTRUE\t1800000000\t__Secure-3PSID\tsecretval"));
    }
}
