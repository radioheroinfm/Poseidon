//! Local Hermes gateway discovery via `hermes gateway ensure --json`
//! and session-ticket mint over ~/.hermes/gateway.sock
//!
//! Facts: docs/upstream/HERMES_FACTS_2026-11-14.md
//!        docs/upstream/ENSURE_AND_TICKET_2026-11-14.md

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use log::{info, debug};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EnsureEndpoint {
    pub api_origin: String,
    pub instance_id: String,
    pub profile_id: String,
    #[serde(default)]
    pub control_home: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub code_sha: Option<String>,
    #[serde(default)]
    pub runtime_protocol: Option<u32>,
    #[serde(default)]
    pub supervisor: Option<String>,
    #[serde(default)]
    pub authority_epoch: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EnsurePayload {
    pub state: String,
    #[serde(default)]
    pub endpoint: Option<EnsureEndpoint>,
    #[serde(default)]
    pub reason_code: Option<String>,
    #[serde(default)]
    pub detail: Option<serde_json::Value>,
    #[serde(default)]
    pub client_code_sha: Option<String>,
}

fn hermes_home() -> PathBuf {
    if let Ok(h) = std::env::var("HERMES_HOME") {
        let h = h.trim();
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".hermes")
}

fn find_hermes_bin() -> PathBuf {
    if let Ok(p) = which::which("hermes") {
        return p;
    }
    if let Some(home) = dirs::home_dir() {
        for cand in [
            home.join(".hermes/bin/hermes"),
            home.join(".local/bin/hermes"),
            home.join("hermes-agent/.venv/bin/hermes"),
        ] {
            if cand.exists() {
                return cand;
            }
        }
    }
    PathBuf::from("hermes")
}

/// Probe TCP — true if something accepts connections on host:port.
pub fn tcp_port_open(host: &str, port: u16) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::Duration;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let Ok(addrs) = (bare, port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
            return true;
        }
    }
    false
}

/// Parse host + port from api_origin like `http://127.0.0.1:55555`.
pub fn origin_host_port(api_origin: &str) -> Result<(String, u16), String> {
    let without = api_origin
        .strip_prefix("http://")
        .or_else(|| api_origin.strip_prefix("https://"))
        .ok_or_else(|| format!("bad api_origin: {}", api_origin))?;
    let host_port = without.split('/').next().unwrap_or(without);
    if let Some((h, p)) = host_port.rsplit_once(':') {
        let port: u16 = p
            .parse()
            .map_err(|_| format!("bad port in api_origin: {}", api_origin))?;
        Ok((h.to_string(), port))
    } else {
        Ok((host_port.to_string(), 80))
    }
}

/// ensure --json, then confirm the HTTP port actually accepts TCP.
/// Retries ensure if the announced port is refused (stale supervisor / dead process).
pub fn gateway_ensure_reachable() -> Result<EnsurePayload, String> {
    for attempt in 1..=3 {
        let payload = gateway_ensure_json()?;
        if payload.state != "ready" {
            return Err(format!(
                "gateway not ready: state={} reason={:?} (attempt {})",
                payload.state, payload.reason_code, attempt
            ));
        }
        let ep = payload
            .endpoint
            .as_ref()
            .ok_or_else(|| "ensure ready but no endpoint".to_string())?;
        let (host, port) = origin_host_port(&ep.api_origin)?;
        if tcp_port_open(&host, port) {
            info!(
                "gateway reachable at {}:{} (attempt {})",
                host, port, attempt
            );
            return Ok(payload);
        }
        warn!(
            "ensure said ready at {}:{} but connection refused (attempt {}) — re-ensure",
            host, port, attempt
        );
        std::thread::sleep(std::time::Duration::from_millis(400 * attempt as u64));
    }
    Err(
        "gateway ensure reports ready but 127.0.0.1 port refuses TCP connections. Run on host: hermes gateway ensure --json && ss -ltnp | grep -E 'hermes|:55'"
            .into(),
    )
}

/// Run `hermes gateway ensure --json` and parse endpoint.
pub fn gateway_ensure_json() -> Result<EnsurePayload, String> {
    let bin = find_hermes_bin();
    let home = hermes_home();
    info!("gateway ensure --json via {:?} HERMES_HOME={:?}", bin, home);

    // Kolyan N4: timeout so hung ensure cannot block UI forever
    let output = {
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel();
        let bin_c = bin.clone();
        let home_c = home.clone();
        std::thread::spawn(move || {
            let r = Command::new(&bin_c)
                .args(["gateway", "ensure", "--json"])
                .env("HERMES_HOME", &home_c)
                .output();
            let _ = tx.send(r);
        });
        match rx.recv_timeout(Duration::from_secs(45)) {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => {
                return Err(format!("spawn hermes gateway ensure: {}", e));
            }
            Err(_) => {
                return Err("hermes gateway ensure --json timed out after 45s".into());
            }
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "hermes gateway ensure failed ({}): {}",
            output.status, stderr
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    if let Ok(p) = serde_json::from_str::<EnsurePayload>(trimmed) {
        return Ok(p);
    }
    // Fallback: last JSON-looking line
    let line = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with('{'))
        .ok_or_else(|| format!("no JSON in ensure stdout: {}", stdout))?;

    serde_json::from_str(line).map_err(|e| format!("parse ensure JSON: {} ({})", e, line))
}

fn resolve_sock_path(home: &Path) -> PathBuf {
    let pointer = home.join("gateway.sock.path");
    if pointer.exists() {
        if let Ok(p) = std::fs::read_to_string(&pointer) {
            let p = p.trim();
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
    }
    home.join("gateway.sock")
}

/// Mint one-use session ticket via control socket.
pub fn mint_session_ticket(
    instance_id: &str,
    profile_id: &str,
) -> Result<String, String> {
    mint_session_ticket_for(instance_id, profile_id, "interactive")
}

/// Mint ticket with explicit purpose (`interactive` for WS, `native-http` for REST).
pub fn mint_session_ticket_for(
    instance_id: &str,
    profile_id: &str,
    purpose: &str,
) -> Result<String, String> {
    let home = hermes_home();
    let sock = resolve_sock_path(&home);
    if !sock.exists() {
        return Err(format!("gateway.sock not found at {:?}", sock));
    }

    // Electron: ticketScope(purpose) → { scope: "host" } only for interactive
    let mut params = serde_json::json!({
        "profile_id": profile_id,
        "instance_id": instance_id,
        "purpose": purpose
    });
    if purpose == "interactive" {
        params["scope"] = serde_json::json!("host");
    }

    let req = serde_json::json!({
        "protocol": 1,
        "id": 1,
        "verb": "session-ticket",
        "params": params
    });

    let mut stream = UnixStream::connect(&sock)
        .map_err(|e| format!("connect {:?}: {}", sock, e))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .ok();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .ok();

    let body = req.to_string() + "\n";
    stream
        .write_all(body.as_bytes())
        .map_err(|e| format!("write ticket request: {}", e))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("read ticket reply: {}", e))?;

    debug!("ticket reply received ({} bytes)", line.trim().len());

    let reply: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|e| format!("parse ticket reply: {}", e))?;

    if reply.get("protocol").and_then(|v| v.as_u64()) != Some(1) {
        return Err("ticket reply protocol != 1".into());
    }
    if reply.get("id").and_then(|v| v.as_u64()) != Some(1) {
        return Err("ticket reply id != 1".into());
    }
    if reply.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return Err(format!(
            "ticket denied: {}",
            reply.get("error").and_then(|e| e.as_str()).unwrap_or("unknown")
        ));
    }

    let grant = reply
        .get("result")
        .ok_or_else(|| "ticket reply missing result".to_string())?;

    let ticket = grant
        .get("ticket")
        .and_then(|t| t.as_str())
        .ok_or_else(|| "ticket reply missing result.ticket".to_string())?;

    if let Some(iid) = grant.get("instance_id").and_then(|v| v.as_str()) {
        if iid != instance_id {
            return Err(format!(
                "ticket instance_id mismatch: {} != {}",
                iid, instance_id
            ));
        }
    }
    if let Some(pid) = grant.get("profile_id").and_then(|v| v.as_str()) {
        if pid != profile_id {
            return Err(format!(
                "ticket profile_id mismatch: {} != {}",
                pid, profile_id
            ));
        }
    }

    Ok(ticket.to_string())
}

/// api_origin "http://127.0.0.1:55057" → ws base
pub fn api_origin_to_ws_base(api_origin: &str) -> Result<String, String> {
    let u = api_origin.trim_end_matches('/');
    if let Some(rest) = u.strip_prefix("https://") {
        Ok(format!("wss://{}", rest))
    } else if let Some(rest) = u.strip_prefix("http://") {
        Ok(format!("ws://{}", rest))
    } else {
        Err(format!("unsupported api_origin: {}", api_origin))
    }
}

/// Full local dial URL with fresh ticket.
pub fn mint_local_ws_url() -> Result<String, String> {
    let payload = gateway_ensure_reachable()?;
    let ep = payload
        .endpoint
        .ok_or_else(|| "ensure ready but no endpoint".to_string())?;

    let ticket = mint_session_ticket(&ep.instance_id, &ep.profile_id)?;
    let base = api_origin_to_ws_base(&ep.api_origin)?;
    let nonce = uuid_v4_simple();
    let url = format!(
        "{}/api/ws?native_dial={}&ticket={}",
        base,
        nonce,
        url_encode(&ticket)
    );
    info!("minted local WS dial for instance {}", ep.instance_id);
    Ok(url)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn uuid_v4_simple() -> String {
    // RFC-ish UUID from random-ish bits (not crypto; fine for dial nonce)
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let a = (nanos & 0xffff_ffff) as u32;
    let b = ((nanos >> 32) & 0xffff) as u16;
    let c = (0x4000 | (((nanos >> 48) as u16) & 0x0fff)) as u16; // version 4
    let d = (0x8000 | (((nanos >> 60) as u16) & 0x3fff)) as u16; // variant
    let e = (nanos >> 16) as u64;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        a,
        b,
        c,
        d,
        e & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_origin_http() {
        assert_eq!(
            api_origin_to_ws_base("http://127.0.0.1:55057").unwrap(),
            "ws://127.0.0.1:55057"
        );
    }

    #[test]
    fn parse_ensure_fixture() {
        let j = r#"{"state":"ready","endpoint":{"api_origin":"http://127.0.0.1:55057","instance_id":"abc","profile_id":"/home/t/.hermes","capabilities":[]}}"#;
        let p: EnsurePayload = serde_json::from_str(j).unwrap();
        assert_eq!(p.state, "ready");
        assert_eq!(p.endpoint.unwrap().api_origin, "http://127.0.0.1:55057");
    }
}

/// Dial with upstream subprotocols from Rust (no browser Origin).
/// Returns first server text frame or status string.
pub fn probe_gateway_ws() -> Result<String, String> {
    let full = mint_local_ws_url()?;
    let parsed = url_parse_ticket(&full)?;
    let (dial_url, ticket) = parsed;

    use tungstenite::client::IntoClientRequest;
    use tungstenite::http::header::{SEC_WEBSOCKET_PROTOCOL, HeaderValue};
    use tungstenite::Message;

    let mut req = dial_url
        .as_str()
        .into_client_request()
        .map_err(|e| format!("ws request: {}", e))?;

    // hermes-gateway-v1 + hermes-gateway-ticket.<ticket>
    let proto = format!("hermes-gateway-v1, hermes-gateway-ticket.{}", ticket);
    req.headers_mut().insert(
        SEC_WEBSOCKET_PROTOCOL,
        HeaderValue::from_str(&proto).map_err(|e| format!("protocol header: {}", e))?,
    );
    // Do not send Origin (tungstenite won't add browser Origin)

    // TCP timeout so hung gateway cannot block forever
    let (mut socket, response) = {
        use std::net::TcpStream;
        let host_port = dial_url
            .trim_start_matches("ws://")
            .trim_start_matches("wss://")
            .split('/')
            .next()
            .ok_or_else(|| "bad dial url host".to_string())?;
        let stream = TcpStream::connect(host_port)
            .map_err(|e| format!("tcp connect {}: {}", host_port, e))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| format!("set_read_timeout: {}", e))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| format!("set_write_timeout: {}", e))?;
        tungstenite::client::client(req, stream).map_err(|e| format!("ws handshake: {}", e))?
    };
    let status = response.status();
    let accepted = response
        .headers()
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    // Read first text frame (gateway.ready expected).
    let mut first = None;
    for _ in 0..5 {
        match socket.read() {
            Ok(Message::Text(txt)) => {
                first = Some(txt);
                break;
            }
            Ok(Message::Ping(p)) => {
                let _ = socket.send(Message::Pong(p));
            }
            Ok(Message::Close(_)) => {
                break;
            }
            Ok(_) => continue,
            Err(e) => return Err(format!("ws read after {}: {}", status, e)),
        }
    }

    let _ = socket.close(None);

    Ok(format!(
        "status={} accepted_protocol={} first={}",
        status,
        accepted,
        first
            .map(|s| {
                if s.chars().nth(240).is_some() {
                    format!("{}…", s.chars().take(240).collect::<String>())
                } else {
                    s
                }
            })
            .unwrap_or_else(|| "(no text frame)".into())
    ))
}

fn url_parse_ticket(full: &str) -> Result<(String, String), String> {
    // Manual parse to avoid extra dep: split query
    let url = full.to_string();
    let ticket_key = "ticket=";
    let idx = url
        .find(ticket_key)
        .ok_or_else(|| "minted url missing ticket=".to_string())?;
    let rest = &url[idx + ticket_key.len()..];
    let ticket = rest
        .split('&')
        .next()
        .unwrap_or("")
        .to_string();
    if ticket.is_empty() {
        return Err("empty ticket".into());
    }
    // Remove ticket from query, keep native_dial
    let without = if url.contains(&format!("&ticket={}", ticket)) {
        url.replace(&format!("&ticket={}", ticket), "")
    } else if url.contains(&format!("?ticket={}", ticket)) {
        // ticket only param unlikely
        url.replace(&format!("?ticket={}", ticket), "?")
    } else {
        url.replace(&format!("ticket={}", ticket), "")
    };
    let without = without.replace("?&", "?").trim_end_matches('?').to_string();
    Ok((without, ticket))
}
