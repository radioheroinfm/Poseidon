//! Tauri commands, вызываемые из desktop-bridge.

use crate::gateway::{GatewayManager, GatewayStatus};
use crate::connection_state::{ActiveRoute, BootProgress, ConnectionInfo, ConnectionState};
use crate::ws_bridge::{Emit, WsBridge, WsEvent, WsStatus, LEGACY_ID};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayWsUrlResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ws_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub platform: String,
    pub arch: String,
    pub version: String,
    pub tauri_version: String,
    pub is_tauri: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDialogOptions {
    pub title: Option<String>,
    pub default_path: Option<String>,
    pub directory: Option<bool>,
    pub multiple: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDialogOptions {
    pub title: Option<String>,
    pub default_path: Option<String>,
}

// ---------------------------------------------------------------------------
// System
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_system_info() -> SystemInfo {
    SystemInfo {
        platform: get_platform(),
        arch: std::env::consts::ARCH.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        tauri_version: tauri::VERSION.to_string(),
        is_tauri: true,
    }
}

#[tauri::command]
pub fn get_platform() -> String {
    match std::env::consts::OS {
        "macos" => "darwin".to_string(),
        "windows" => "win32".to_string(),
        other => other.to_string(),
    }
}

#[tauri::command]
pub fn get_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// ---------------------------------------------------------------------------
// Window controls
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn window_minimize<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.minimize().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn window_maximize<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_maximized().map_err(|e| e.to_string())? {
            window.unmaximize().map_err(|e| e.to_string())?;
        } else {
            window.maximize().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn window_close<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn window_is_maximized<R: Runtime>(app: AppHandle<R>) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window("main") {
        window.is_maximized().map_err(|e| e.to_string())
    } else {
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn show_open_dialog<R: Runtime>(
    app: AppHandle<R>,
    options: Option<OpenDialogOptions>,
) -> Result<Option<Vec<String>>, String> {
    let mut builder = app.dialog().file();

    // Read flags before moving fields out of options
    let is_dir = options.as_ref().and_then(|o| o.directory).unwrap_or(false);
    let multiple = options.as_ref().and_then(|o| o.multiple).unwrap_or(false);

    if let Some(opts) = options {
        if let Some(title) = opts.title {
            builder = builder.set_title(title);
        }
        if let Some(default_path) = opts.default_path {
            builder = builder.set_directory(default_path);
        }
    }

    if is_dir {
        let result = builder.blocking_pick_folder();
        Ok(result.map(|path: FilePath| vec![path.to_string()]))
    } else if multiple {
        let result = builder.blocking_pick_files();
        Ok(result.map(|paths| {
            paths.into_iter().map(|p: FilePath| p.to_string()).collect()
        }))
    } else {
        let result = builder.blocking_pick_file();
        Ok(result.map(|path: FilePath| vec![path.to_string()]))
    }
}

#[tauri::command]
pub async fn show_save_dialog<R: Runtime>(
    app: AppHandle<R>,
    options: Option<SaveDialogOptions>,
) -> Result<Option<String>, String> {
    let mut builder = app.dialog().file();

    if let Some(opts) = options {
        if let Some(title) = opts.title {
            builder = builder.set_title(title);
        }
        if let Some(default_path) = opts.default_path {
            builder = builder.set_file_name(default_path);
        }
    }

    let result = builder.blocking_save_file();

    Ok(result.map(|path: FilePath| path.to_string()))
}

// ---------------------------------------------------------------------------
// Shell (with validation — ADR Security)
// ---------------------------------------------------------------------------

/// Разрешаем только http/https/mailto для внешних ссылок.
fn validate_external_url(url: &str) -> Result<(), String> {
    let lower = url.trim().to_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
    {
        Ok(())
    } else {
        Err(format!(
            "open_external: blocked URL scheme (only http/https/mailto allowed): {}",
            url
        ))
    }
}

/// Блокируем опасные схемы и пустые пути.
fn validate_open_path(path: &str) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("open_path: empty path".into());
    }
    let lower = trimmed.to_lowercase();
    // Block URL-like schemes. "javascript:foo" has no "://".
    // Only treat as scheme if prefix is [a-z][a-z0-9+.-]* and does not contain '/'.
    // This allows paths like "/tmp/12:30.txt".
    if let Some(idx) = lower.find(':') {
        let scheme = &lower[..idx];
        let is_scheme = !scheme.is_empty()
            && !scheme.contains('/')
            && scheme
                .chars()
                .enumerate()
                .all(|(i, c)| {
                    if i == 0 {
                        c.is_ascii_alphabetic()
                    } else {
                        c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-'
                    }
                });
        if is_scheme {
            let is_windows_drive = scheme.len() == 1;
            if !is_windows_drive && scheme != "file" {
                return Err(format!(
                    "open_path: blocked path with scheme '{}': {}",
                    scheme, path
                ));
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn open_external(url: String) -> Result<(), String> {
    validate_external_url(&url)?;
    open::that(&url).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_path(path: String) -> Result<(), String> {
    validate_open_path(&path)?;
    open::that(&path).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn quit_app<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Gateway
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn gateway_start(
    state: State<'_, Arc<GatewayManager>>,
) -> Result<GatewayStatus, String> {
    let mgr = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || mgr.start())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn gateway_stop(
    state: State<'_, Arc<GatewayManager>>,
) -> Result<GatewayStatus, String> {
    state.stop()
}

#[tauri::command]
pub async fn gateway_status(
    state: State<'_, Arc<GatewayManager>>,
) -> Result<GatewayStatus, String> {
    state.status()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_allows_http_https_mailto() {
        assert!(validate_external_url("https://example.com").is_ok());
        assert!(validate_external_url("http://localhost:8642").is_ok());
        assert!(validate_external_url("mailto:a@b.com").is_ok());
    }

    #[test]
    fn external_url_blocks_dangerous_schemes() {
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("data:text/html,hi").is_err());
    }

    #[test]
    fn open_path_rejects_empty_and_schemes() {
        assert!(validate_open_path("").is_err());
        assert!(validate_open_path("javascript:foo").is_err());
        assert!(validate_open_path("data:text/html,hi").is_err());
        assert!(validate_open_path("http://example.com").is_err());
        assert!(validate_open_path("/tmp/test.txt").is_ok());
        assert!(validate_open_path("/tmp/12:30.txt").is_ok()); // colon in filename
        assert!(validate_open_path("C:\\Users\\test").is_ok()); // Windows drive
    }
}


/// Upstream-shaped: { ok, wsUrl } | { ok: false, error }
/// Local: hermes gateway ensure --json + session-ticket on gateway.sock
#[tauri::command]
pub async fn get_gateway_ws_url(
    _state: State<'_, Arc<GatewayManager>>,
    bridge: State<'_, Arc<WsBridge>>,
) -> Result<GatewayWsUrlResult, String> {
    let bridge = Arc::clone(&bridge);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        {
            match crate::local_gateway::mint_local_ws_url() {
                Ok(ws_url) => {
                    if let Some(port) = crate::ws_bridge::ws_url_port(&ws_url) {
                        bridge.allow_port(port);
                    }
                    Ok(GatewayWsUrlResult {
                        ok: true,
                        ws_url: Some(ws_url),
                        error: None,
                    })
                }
                Err(e) => {
                    log::warn!("mint_local_ws_url: {}", e);
                    Ok(GatewayWsUrlResult {
                        ok: false,
                        ws_url: None,
                        error: Some(e),
                    })
                }
            }
        }
        #[cfg(not(unix))]
        {
            Ok(GatewayWsUrlResult {
                ok: false,
                ws_url: None,
                error: Some("local ticket mint not implemented on this OS yet".into()),
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Run `hermes gateway ensure --json` and return parsed payload (debug / Spike 1).
#[tauri::command]
pub async fn gateway_ensure_json() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(unix)]
        {
            let payload = crate::local_gateway::gateway_ensure_json()?;
            serde_json::to_value(payload).map_err(|e| e.to_string())
        }
        #[cfg(not(unix))]
        {
            Err("gateway ensure --json only on unix for now".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}


#[tauri::command]
pub async fn gateway_ensure(
    state: State<'_, Arc<GatewayManager>>,
) -> Result<GatewayStatus, String> {
    let mgr = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let st = mgr.status()?;
        if st.running && st.port_open {
            return Ok(st);
        }
        mgr.start()
    })
    .await
    .map_err(|e| e.to_string())?
}


// ---------------------------------------------------------------------------
// Connection (Epoch 3 P0 — ensure + route + boot)
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn get_connection(
    conn: State<'_, Arc<ConnectionState>>,
    bridge: State<'_, Arc<WsBridge>>,
) -> Result<ConnectionInfo, String> {
    let conn = Arc::clone(&conn);
    let bridge = Arc::clone(&bridge);
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        {
            // Always run ensure --json so api_origin stays current after gateway restart.
            // (Ready-cache hid dead ports → REST Unauthorized / connection refused.)
            conn.set_boot(BootProgress {
                phase: "ensure".into(),
                ready: false,
                detail: Some("hermes gateway ensure --json".into()),
                percent: Some(30),
            });
            match crate::local_gateway::gateway_ensure_reachable() {
                Ok(payload) => {
                    let ep = payload.endpoint;
                    let (api_origin, instance_id, profile_id, code_sha, supervisor) = match &ep {
                        Some(e) => (
                            Some(e.api_origin.clone()),
                            Some(e.instance_id.clone()),
                            Some(e.profile_id.clone()),
                            e.code_sha.clone(),
                            e.supervisor.clone(),
                        ),
                        None => (None, None, None, None, None),
                    };
                    // Do NOT mint a 30s one-use ticket here; renderer calls getGatewayWsUrl()
                    // right before opening WS. Announce the trusted port from ensure --json.
                    let origin = api_origin.clone();
                    if let Some(ref o) = origin {
                        if let Ok((_host, port)) = crate::local_gateway::origin_host_port(o) {
                            bridge.allow_port(port);
                        }
                    }
                    let info = ConnectionInfo {
                        kind: if payload.state == "ready" {
                            "local".into()
                        } else {
                            "none".into()
                        },
                        state: payload.state.clone(),
                        mode: "local".into(),
                        api_origin: origin.clone(),
                        base_url: origin,
                        instance_id,
                        profile_id,
                        profile: Some("default".into()),
                        connection_id: Some("local".into()),
                        ws_url: None,
                        code_sha,
                        supervisor,
                        auth_mode: Some("native".into()),
                        token: Some(String::new()),
                        message: payload.detail.map(|d| d.to_string()),
                    };
                    conn.set_last(info.clone());
                    conn.set_boot(BootProgress {
                        phase: if info.state == "ready" { "ready".into() } else { "ensure".into() },
                        ready: info.state == "ready",
                        detail: info.api_origin.clone().or(Some("ensure done".into())),
                        percent: Some(if info.state == "ready" { 100 } else { 40 }),
                    });
                    Ok(info)
                }
                Err(e) => {
                    let info = ConnectionInfo {
                        kind: "none".into(),
                        state: "error".into(),
                        message: Some(e.clone()),
                        ..ConnectionInfo::default()
                    };
                    conn.set_last(info.clone());
                    conn.set_boot(BootProgress {
                        phase: "error".into(),
                        ready: false,
                        detail: Some(e.clone()),
                        percent: Some(0),
                    });
                    Ok(info)
                }
            }
        }
        #[cfg(not(unix))]
        {
            Ok(ConnectionInfo {
                kind: "none".into(),
                state: "unsupported".into(),
                message: Some("local connection path is unix-only for now".into()),
                ..ConnectionInfo::default()
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_active_connection_route(
    conn: State<'_, Arc<ConnectionState>>,
    route: ActiveRoute,
) -> Result<ActiveRoute, String> {
    conn.set_route(route.clone());
    Ok(route)
}

#[tauri::command]
pub async fn get_active_connection_route(
    conn: State<'_, Arc<ConnectionState>>,
) -> Result<ActiveRoute, String> {
    Ok(conn.get_route())
}

#[tauri::command]
pub async fn get_boot_progress(
    conn: State<'_, Arc<ConnectionState>>,
) -> Result<BootProgress, String> {
    Ok(conn.get_boot())
}

/// Rust-side WS probe (canonical subprotocols, no browser Origin).
#[tauri::command]
pub async fn probe_gateway_ws() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(unix)]
        {
            crate::local_gateway::probe_gateway_ws()
        }
        #[cfg(not(unix))]
        {
            Err("probe_gateway_ws is unix-only for now".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}



// ---------------------------------------------------------------------------
// ADR-015 / Kolyan patch-01 — multi-session WS (URL from renderer)
// ---------------------------------------------------------------------------

fn make_emitter(app: AppHandle) -> Emit {
    Arc::new(move |ev: WsEvent| {
        match ev {
            WsEvent::Frame { id, data } => {
                let _ = app.emit(
                    "gateway-ws-session-frame",
                    serde_json::json!({ "id": id, "data": data }),
                );
                // legacy alias for placeholder smoke
                let _ = app.emit("gateway-ws-frame", data);
            }
            WsEvent::Status {
                id,
                connected,
                message,
                code,
            } => {
                let _ = app.emit(
                    "gateway-ws-session-status",
                    serde_json::json!({
                        "id": id,
                        "connected": connected,
                        "message": message,
                        "code": code,
                    }),
                );
                let _ = app.emit(
                    "gateway-ws-status",
                    WsStatus {
                        connected,
                        message,
                    },
                );
            }
        }
    })
}

#[tauri::command]
pub async fn gateway_ws_open(
    app: AppHandle,
    bridge: State<'_, Arc<WsBridge>>,
    id: String,
    url: String,
    protocols: Option<Vec<String>>,
) -> Result<WsStatus, String> {
    let protocols = protocols.unwrap_or_default();
    let bridge = Arc::clone(&bridge);
    tauri::async_runtime::spawn_blocking(move || {
        // Security: never allow_port from renderer-controlled URL!
        // Only trusted Rust calls (get_connection, get_gateway_ws_url, gateway_ws_connect)
        // may announce the gateway port. Always redact ticket= before logging.
        let safe_url = crate::ws_bridge::redact_url_tickets(&url);
        log::info!("gateway_ws_open id={} url={}", id, safe_url);
        bridge.open(make_emitter(app), &id, &url, &protocols)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn gateway_ws_send(
    bridge: State<'_, Arc<WsBridge>>,
    text: String,
    id: Option<String>,
) -> Result<(), String> {
    let id = id.unwrap_or_else(|| LEGACY_ID.to_string());
    bridge.send_to(&id, text)
}

#[tauri::command]
pub async fn gateway_ws_close(
    bridge: State<'_, Arc<WsBridge>>,
    id: Option<String>,
    code: Option<u16>,
    reason: Option<String>,
) -> Result<WsStatus, String> {
    let _ = (code, reason);
    let id = id.unwrap_or_else(|| LEGACY_ID.to_string());
    bridge.close_id(&id)
}

#[tauri::command]
pub async fn gateway_ws_connect(
    app: AppHandle,
    bridge: State<'_, Arc<WsBridge>>,
) -> Result<WsStatus, String> {
    let bridge = Arc::clone(&bridge);
    tauri::async_runtime::spawn_blocking(move || -> Result<WsStatus, String> {
        #[cfg(unix)]
        {
            let full = crate::local_gateway::mint_local_ws_url()?;
            let (dial_url, ticket) = crate::ws_bridge::parse_ticket_url(&full)?;
            if let Some(port) = crate::ws_bridge::ws_url_port(&dial_url) {
                bridge.allow_port(port);
            }
            let protocols = vec![
                "hermes-gateway-v1".to_string(),
                format!("hermes-gateway-ticket.{}", ticket),
            ];
            bridge.open(make_emitter(app), LEGACY_ID, &dial_url, &protocols)
        }
        #[cfg(not(unix))]
        {
            let _ = (&app, &bridge);
            Err("ws_bridge legacy connect is unix-only for now".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn gateway_ws_status(
    bridge: State<'_, Arc<WsBridge>>,
) -> Result<WsStatus, String> {
    Ok(WsStatus {
        connected: bridge.is_connected(),
        message: Some(if bridge.is_connected() {
            "legacy session open".into()
        } else {
            "no legacy session".into()
        }),
    })
}



// ---------------------------------------------------------------------------
// hermesDesktop.api — Electron-compatible REST proxy (renderer never fetches)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HermesApiRequest {
    pub path: String,
    pub method: Option<String>,
    pub body: Option<serde_json::Value>,
    #[allow(dead_code)]
    pub connection_id: Option<String>,
    pub profile: Option<String>,
    #[allow(dead_code)]
    pub priority: Option<String>,
    pub timeout_ms: Option<u64>,
}

#[tauri::command]
pub async fn hermes_api(request: HermesApiRequest) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        {
            hermes_api_local(request)
        }
        #[cfg(not(unix))]
        {
            let _ = request;
            Err("hermes_api is unix-only for now".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(any(unix, test))]
fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().nth(max_chars).is_some() {
        format!("{}…", s.chars().take(max_chars).collect::<String>())
    } else {
        s.to_string()
    }
}

#[cfg(any(unix, test))]
fn validate_header_value(name: &str, val: &str) -> Result<(), String> {
    if val.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(format!("invalid control characters in {}", name));
    }
    Ok(())
}

#[cfg(any(unix, test))]
fn validate_http_method(method: &str) -> Result<String, String> {
    let m = method.trim().to_ascii_uppercase();
    if m.is_empty() || !m.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(format!("invalid HTTP method: {}", truncate_chars(method, 32)));
    }
    Ok(m)
}

#[cfg(any(unix, test))]
fn validate_request_path(path: &str) -> Result<String, String> {
    if path.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0 || b == b' ') {
        return Err("invalid characters in hermes_api path".into());
    }
    let normalized = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{}", path)
    };
    Ok(normalized)
}

#[cfg(any(unix, test))]
fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let line_end_rel = raw[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "malformed chunked response: missing CRLF".to_string())?;
        let size_line = std::str::from_utf8(&raw[pos..pos + line_end_rel])
            .map_err(|_| "malformed chunked response: non-UTF8 size".to_string())?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("malformed chunk size: {}", size_hex))?;
        pos += line_end_rel + 2;
        if size == 0 {
            return Ok(out);
        }
        let end = pos
            .checked_add(size)
            .ok_or_else(|| "chunk size overflow".to_string())?;
        if end > raw.len() {
            return Err("truncated chunked response".into());
        }
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw.len() < pos + 2 || &raw[pos..pos + 2] != b"\r\n" {
            return Err("malformed chunked response: missing chunk terminator".into());
        }
        pos += 2;
    }
    Err("unterminated chunked response".into())
}

#[cfg(any(unix, test))]
fn split_http_response(buf: &[u8]) -> Result<(String, u16, bool, Vec<u8>), String> {
    let (hdr_end, sep_len) = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| buf.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)))
        .ok_or_else(|| "malformed HTTP response: missing header terminator".to_string())?;
    let header_text = String::from_utf8_lossy(&buf[..hdr_end]);
    let mut lines = header_text.lines();
    let status_line = lines.next().unwrap_or("").trim().to_string();
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let is_chunked = lines.any(|l| {
        l.split_once(':')
            .map(|(k, v)| {
                k.trim().eq_ignore_ascii_case("transfer-encoding")
                    && v.to_ascii_lowercase().contains("chunked")
            })
            .unwrap_or(false)
    });
    let raw_body = &buf[hdr_end + sep_len..];
    let body = if is_chunked {
        decode_chunked_body(raw_body)?
    } else {
        raw_body.to_vec()
    };
    Ok((status_line, status_code, is_chunked, body))
}

#[cfg(unix)]
fn hermes_api_local(request: HermesApiRequest) -> Result<serde_json::Value, String> {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::Duration;

    let url_path = validate_request_path(&request.path)?;
    let method = validate_http_method(request.method.as_deref().unwrap_or("GET"))?;
    if let Some(ref profile) = request.profile {
        if !profile.is_empty() {
            validate_header_value("X-Hermes-Profile", profile)?;
        }
    }

    let ensure = crate::local_gateway::gateway_ensure_reachable()?;
    let ep = ensure
        .endpoint
        .ok_or_else(|| "ensure returned no endpoint".to_string())?;
    let origin = ep.api_origin.trim_end_matches('/').to_string();
    if origin.starts_with("https://") {
        return Err(format!("https api_origin not supported by native loopback proxy: {}", origin));
    }
    let (host, port) = crate::local_gateway::origin_host_port(&origin)?;
    let bare_host = host.trim_start_matches('[').trim_end_matches(']');
    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{}:{}", host, port)
    };

    // Electron: purpose=native-http + X-Hermes-Gateway-Ticket (local-gateway.ts)
    let ticket = crate::local_gateway::mint_session_ticket_for(
        &ep.instance_id,
        &ep.profile_id,
        "native-http",
    )?;
    validate_header_value("X-Hermes-Gateway-Ticket", &ticket)?;

    let body_str = request
        .body
        .as_ref()
        .map(|b| serde_json::to_string(b).unwrap_or_else(|_| "{}".into()));

    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nAccept: application/json\r\nX-Hermes-Gateway-Ticket: {}\r\nConnection: close\r\n",
        method, url_path, host_header, ticket
    );
    if let Some(ref profile) = request.profile {
        if !profile.is_empty() {
            req.push_str(&format!("X-Hermes-Profile: {}\r\n", profile));
        }
    }
    if let Some(ref b) = body_str {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    if let Some(ref b) = body_str {
        req.push_str(b);
    }

    let addrs = (bare_host, port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {}:{}: {}", host, port, e))?;
    let mut stream_opt = None;
    let mut last_err = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(s) => {
                stream_opt = Some(s);
                break;
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    let mut stream = match stream_opt {
        Some(s) => s,
        None => {
            crate::local_gateway::invalidate_ensure_cache();
            return Err(format!("connect {}:{}: {}", host, port, last_err));
        }
    };
    let read_timeout_ms = request.timeout_ms.unwrap_or(15_000).clamp(1_000, 120_000);
    stream.set_read_timeout(Some(Duration::from_millis(read_timeout_ms))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;

    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .map_err(|e| format!("read: {}", e))?;
    let (status_line, status_code, _chunked, body_bytes) = split_http_response(&buf)?;
    let body = String::from_utf8_lossy(&body_bytes).trim().to_string();
    if status_code == 401 || status_code == 403 {
        return Err(format!(
            "hermes_api unauthorized: {} body={}",
            status_line,
            truncate_chars(&body, 200)
        ));
    }
    if !(200..300).contains(&status_code) {
        log::warn!(
            "hermes_api status {} body={}",
            status_line,
            truncate_chars(&body, 120)
        );
    }
    if body.is_empty() {
        if status_code == 204 {
            return Ok(serde_json::json!(null));
        }
        return Err(format!("empty HTTP body from {}{}", origin, url_path));
    }
    match serde_json::from_str::<serde_json::Value>(&body) {
        Ok(val) => {
            if !(200..300).contains(&status_code) {
                Err(format!("hermes_api HTTP {}: {}", status_code, truncate_chars(&body, 300)))
            } else {
                Ok(val)
            }
        }
        Err(e) => Err(format!(
            "hermes_api JSON parse: {} status={} body={}",
            e,
            status_line,
            truncate_chars(&body, 300)
        )),
    }
}

fn normalize_workspace_cwd(home: &str, raw: &str) -> String {
    use std::path::{Component, Path, PathBuf};
    let t = raw.trim();
    if t.is_empty() {
        return home.to_string();
    }
    let home_path = Path::new(home);
    let candidate = Path::new(t);
    let mut normalized = PathBuf::new();
    let is_abs = candidate.is_absolute();
    if !is_abs {
        // Seed with normalized home so relative `..` cannot escape home.
        for c in home_path.components() {
            match c {
                Component::ParentDir => {
                    normalized.pop();
                }
                Component::CurDir => {}
                other => normalized.push(other.as_os_str()),
            }
        }
    }
    let floor_depth = if is_abs { 0 } else { normalized.components().count() };
    for c in candidate.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if normalized.components().count() > floor_depth {
                    normalized.pop();
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        home.to_string()
    } else {
        normalized.to_string_lossy().to_string()
    }
}

#[tauri::command]
pub async fn get_default_project_dir() -> Result<serde_json::Value, String> {
    let dir = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "/tmp".into());
    Ok(serde_json::json!({ "dir": dir }))
}

#[tauri::command]
pub async fn sanitize_workspace_cwd(path: Option<String>) -> Result<serde_json::Value, String> {
    let home = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "/tmp".into());
    let cwd = normalize_workspace_cwd(&home, path.as_deref().unwrap_or(""));
    Ok(serde_json::json!({ "cwd": cwd }))
}

// ---------------------------------------------------------------------------
// UI log file
// ---------------------------------------------------------------------------

fn ui_log_path() -> std::path::PathBuf {
    if let Ok(root) = std::env::var("POSEIDON_ROOT") {
        return std::path::PathBuf::from(root).join("logs").join("poseidon-ui.log");
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut dir = cwd.clone();
    for _ in 0..6 {
        if dir.join("package.json").exists() && dir.join("src-tauri").exists() {
            return dir.join("logs").join("poseidon-ui.log");
        }
        if !dir.pop() {
            break;
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join(".poseidon")
        .join("logs")
        .join("poseidon-ui.log")
}

fn redact_ui_log_line(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    const SENSITIVE_MARKERS: [&str; 6] = [
        "ticket=",
        "hermes-gateway-ticket.",
        "x-hermes-gateway-ticket",
        "authorization:",
        "bearer ",
        "token=",
    ];
    if SENSITIVE_MARKERS.iter().any(|m| lower.contains(m)) {
        "[redacted sensitive line]".to_string()
    } else {
        line.to_string()
    }
}

#[tauri::command]
pub async fn append_ui_log(line: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Write;
        let path = ui_log_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {:?}: {}", parent, e))?;
        }
        // Soft size cap ~2 MiB: truncate by renaming aside
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.len() > 2 * 1024 * 1024 {
                let _ = std::fs::rename(&path, path.with_extension("log.old"));
            }
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("open {:?}: {}", path, e))?;
        let safe = redact_ui_log_line(&line);
        writeln!(f, "[{}] {}", ts, safe).map_err(|e| format!("write: {}", e))?;
        Ok(path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_ui_log_path() -> String {
    ui_log_path().to_string_lossy().to_string()
}

#[cfg(test)]
mod p0_security_tests {
    use super::*;

    #[test]
    fn truncate_chars_handles_multibyte_utf8() {
        let s = "Привет🚀мир";
        let t = truncate_chars(s, 7);
        assert!(t.ends_with('…'));
        assert_eq!(t.chars().count(), 8);
        assert_eq!(truncate_chars("ok", 10), "ok");
    }

    #[test]
    fn header_method_path_reject_crlf() {
        assert!(validate_header_value("X-Hermes-Profile", "default").is_ok());
        assert!(validate_header_value("X-Hermes-Profile", "bad\r\nX-Evil: 1").is_err());
        assert_eq!(validate_http_method("post").unwrap(), "POST");
        assert!(validate_http_method("GET / HTTP/1.1\r\n").is_err());
        assert_eq!(validate_request_path("api/status").unwrap(), "/api/status");
        assert!(validate_request_path("/api/ok\r\nInject: 1").is_err());
        assert!(validate_request_path("/api/has space").is_err());
    }

    #[test]
    fn chunked_decoder_parses_valid_and_rejects_truncated() {
        let raw = b"4\r\n{\"ok\r\n5;ext=1\r\n\":1}\n\r\n0\r\n\r\n";
        let decoded = decode_chunked_body(raw).unwrap();
        assert_eq!(String::from_utf8(decoded).unwrap(), "{\"ok\":1}\n");
        assert!(decode_chunked_body(b"5\r\nabc").is_err());
    }

    #[test]
    fn split_http_response_decodes_chunked_json() {
        let resp = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n9\r\n{\"a\":123}\r\n0\r\n\r\n";
        let (_line, code, chunked, body) = split_http_response(resp).unwrap();
        assert_eq!(code, 200);
        assert!(chunked);
        assert_eq!(String::from_utf8(body).unwrap(), "{\"a\":123}");
    }

    #[test]
    fn sanitize_cwd_blocks_relative_traversal() {
        let home = "/home/user";
        assert_eq!(
            normalize_workspace_cwd(home, "../../etc/passwd").replace('\\', "/"),
            "/home/user/etc/passwd"
        );
        assert_eq!(
            normalize_workspace_cwd(home, "proj/../other").replace('\\', "/"),
            "/home/user/other"
        );
        assert_eq!(
            normalize_workspace_cwd(home, "").replace('\\', "/"),
            "/home/user"
        );
    }

    #[test]
    fn redact_ui_log_catches_all_secret_markers() {
        assert_eq!(redact_ui_log_line("ws?ticket=abc"), "[redacted sensitive line]");
        assert_eq!(redact_ui_log_line("X-Hermes-Gateway-Ticket: xyz"), "[redacted sensitive line]");
        assert_eq!(redact_ui_log_line("Authorization: Bearer secret"), "[redacted sensitive line]");
        assert_eq!(redact_ui_log_line("GET /api/status?token=123"), "[redacted sensitive line]");
        assert_eq!(redact_ui_log_line("normal log line"), "normal log line");
    }
}
