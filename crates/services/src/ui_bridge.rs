//! `ui_bridge`: Line-delimited JSON-RPC bridge over COM2 / VirtIO-Serial
//! exposing capability-checked `procd`, `vfsd`, `termd`, `ai_policyd`, and `svcmgr` APIs
//! to the TypeScript Apple Prism Desktop Shell.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

use ai_policy::{ACTIVE_HINTS, AI_ENGINE_CONFIG, TELEMETRY_RING};
use desktop_shell::vfs::{notify_vfs_change, ramfs};
use svcmgr::ipc::SvcCtlCommand;
use svcmgr::manifest::ServiceState;
use svcmgr::SVCMGR;
use xenithra_protocol::caps::*;

use crate::procd::PROCD;
use crate::termd;

static RX_LINE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

/// Minimal zero-alloc/no_std JSON field extractor for `"key":"val"` or `"key":123`.
fn extract_str(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":\"", key);
    let start = json.find(&pat)? + pat.len();
    let rest = &json[start..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_u64(json: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{}\":", key);
    let start = json.find(&pat)? + pat.len();
    let rest = json[start..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u64>().ok()
}

fn extract_bool(json: &str, key: &str) -> Option<bool> {
    let pat = format!("\"{}\":", key);
    let start = json.find(&pat)? + pat.len();
    let rest = json[start..].trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// Feeds incoming serial bytes from COM2 / VirtIO-Serial and returns JSON-RPC response lines.
pub fn feed_rx_byte<F: FnMut(&str)>(byte: u8, tick: u64, mut tx_line: F) {
    let mut buf = RX_LINE.lock();
    if byte == b'\n' {
        if !buf.is_empty() {
            if let Ok(line) = core::str::from_utf8(&buf) {
                let resp = dispatch_json_rpc(line, tick);
                tx_line(&resp);
            }
            buf.clear();
        }
    } else if buf.len() < 4096 {
        buf.push(byte);
    }
}

pub fn dispatch_json_rpc(line: &str, tick: u64) -> String {
    let id = extract_u64(line, "id").unwrap_or(0);
    let caps = extract_u64(line, "caps").unwrap_or(0) as u32;
    let Some(method) = extract_str(line, "method") else {
        return format!("{{\"id\":{},\"ok\":false,\"error\":\"Missing method\"}}", id);
    };

    match method.as_str() {
        "ping" => format!("{{\"id\":{},\"ok\":true,\"result\":\"pong\"}}", id),
        "procd.list" => {
            if (caps & CAP_PROC) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_PROC denied\"}}", id);
            }
            let procs = PROCD.lock().list();
            let items: Vec<String> = procs
                .iter()
                .map(|p| {
                    format!(
                        "{{\"pid\":{},\"name\":\"{}\",\"state\":\"{}\",\"rss_kb\":{},\"cpu_pct\":{},\"threads\":{},\"priority_boost\":{},\"caps\":{}}}",
                        p.pid,
                        json_escape(&p.name),
                        p.state.as_str(),
                        p.rss_kb,
                        p.cpu_pct,
                        p.threads,
                        p.priority_boost,
                        p.caps
                    )
                })
                .collect();
            format!("{{\"id\":{},\"ok\":true,\"result\":[{}]}}", id, items.join(","))
        }
        "procd.spawn" => {
            if (caps & CAP_PROC) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_PROC denied\"}}", id);
            }
            let name = extract_str(line, "name").unwrap_or_else(|| String::from("app"));
            let rec = PROCD.lock().spawn(&name, caps);
            format!("{{\"id\":{},\"ok\":true,\"result\":{{\"pid\":{}}}}}", id, rec.pid)
        }
        "procd.kill" => {
            if (caps & CAP_PROC) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_PROC denied\"}}", id);
            }
            let pid = extract_u64(line, "pid").unwrap_or(0) as u32;
            match PROCD.lock().kill(pid) {
                Ok(()) => format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id),
                Err(e) => format!("{{\"id\":{},\"ok\":false,\"error\":\"{}\"}}", id, e),
            }
        }
        "vfsd.list_dir" => {
            if (caps & CAP_VFS) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_VFS denied\"}}", id);
            }
            let path = extract_str(line, "path").unwrap_or_else(|| String::from("/"));
            let entries = ramfs().read().list_dir(&path);
            let items: Vec<String> = entries
                .iter()
                .map(|e| {
                    format!(
                        "{{\"name\":\"{}\",\"is_dir\":{},\"size\":{}}}",
                        json_escape(&e.name),
                        e.is_dir,
                        e.size
                    )
                })
                .collect();
            format!("{{\"id\":{},\"ok\":true,\"result\":[{}]}}", id, items.join(","))
        }
        "vfsd.read_file" => {
            if (caps & CAP_VFS) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_VFS denied\"}}", id);
            }
            let path = extract_str(line, "path").unwrap_or_default();
            match ramfs().read().read_file(&path) {
                Some(c) => format!("{{\"id\":{},\"ok\":true,\"result\":\"{}\"}}", id, json_escape(&c)),
                None => format!("{{\"id\":{},\"ok\":false,\"error\":\"File not found\"}}", id),
            }
        }
        "vfsd.write_file" => {
            if (caps & CAP_VFS) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_VFS denied\"}}", id);
            }
            let path = extract_str(line, "path").unwrap_or_default();
            let content = extract_str(line, "content").unwrap_or_default();
            match ramfs().write().write_file(&path, &content) {
                Ok(()) => {
                    notify_vfs_change();
                    format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id)
                }
                Err(e) => format!("{{\"id\":{},\"ok\":false,\"error\":\"{}\"}}", id, e),
            }
        }
        "vfsd.mkdir" => {
            let parent = extract_str(line, "parent").unwrap_or_else(|| String::from("/"));
            let name = extract_str(line, "name").unwrap_or_default();
            match ramfs().write().create_dir(&parent, &name) {
                Ok(()) => {
                    notify_vfs_change();
                    format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id)
                }
                Err(e) => format!("{{\"id\":{},\"ok\":false,\"error\":\"{}\"}}", id, e),
            }
        }
        "vfsd.delete" => {
            let parent = extract_str(line, "parent").unwrap_or_else(|| String::from("/"));
            let name = extract_str(line, "name").unwrap_or_default();
            match ramfs().write().delete(&parent, &name) {
                Ok(()) => {
                    notify_vfs_change();
                    format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id)
                }
                Err(e) => format!("{{\"id\":{},\"ok\":false,\"error\":\"{}\"}}", id, e),
            }
        }
        "termd.exec" => {
            if (caps & CAP_TERM) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_TERM denied\"}}", id);
            }
            let cmd = extract_str(line, "cmd").unwrap_or_default();
            let out = termd::exec_command(&cmd, tick);
            format!("{{\"id\":{},\"ok\":true,\"result\":\"{}\"}}", id, json_escape(&out))
        }
        "ai_policyd.status" => {
            let h = *ACTIVE_HINTS.read();
            let c = *AI_ENGINE_CONFIG.read();
            format!(
                "{{\"id\":{},\"ok\":true,\"result\":{{\"exclusive_ai_mode\":{},\"fallback_active\":{},\"model_name\":\"{}\",\"tokens_per_sec\":{},\"epoch\":{},\"inference_us\":{},\"eviction_weight\":{},\"slab_low_pct\":{},\"slab_high_pct\":{},\"slice_bias_ms\":{},\"compositor_boost\":{},\"ring_pending\":{},\"ring_dropped\":{}}}}}",
                id,
                h.exclusive_ai_mode,
                h.fallback_active,
                c.selected_profile.name(),
                c.tokens_per_sec,
                h.policy_epoch,
                h.last_inference_us,
                h.page_cache_eviction_weight,
                h.slab_low_watermark_pct,
                h.slab_high_watermark_pct,
                h.scheduler_slice_bias_ms,
                h.compositor_priority_boost,
                TELEMETRY_RING.len(),
                TELEMETRY_RING.dropped_count()
            )
        }
        "ai_policyd.set_mode" => {
            if (caps & CAP_AI) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_AI denied\"}}", id);
            }
            let exclusive = extract_bool(line, "exclusive").unwrap_or(false);
            AI_ENGINE_CONFIG.write().exclusive_ai_mode = exclusive;
            format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id)
        }
        "svcmgr.list" => {
            let snap = SVCMGR.lock().snapshot();
            let items: Vec<String> = snap
                .iter()
                .map(|(n, st, r)| {
                    let s = match st {
                        ServiceState::Ready => "Ready",
                        ServiceState::Starting => "Starting",
                        ServiceState::Failed => "Failed",
                        ServiceState::Stopped => "Stopped",
                    };
                    format!("{{\"name\":\"{}\",\"state\":\"{}\",\"restarts\":{}}}", n, s, r)
                })
                .collect();
            format!("{{\"id\":{},\"ok\":true,\"result\":[{}]}}", id, items.join(","))
        }
        "svcmgr.action" => {
            if (caps & CAP_SVC) == 0 {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"CAP_SVC denied\"}}", id);
            }
            let op = extract_str(line, "op").unwrap_or_default();
            let name = extract_str(line, "name").unwrap_or_default();
            let known = [
                "devd", "vfsd", "ai_policyd", "compositor", "shell_srv",
                "explorer", "text_editor", "sys_monitor",
            ];
            let Some(&svc) = known.iter().find(|&&s| s == name.as_str()) else {
                return format!("{{\"id\":{},\"ok\":false,\"error\":\"Unknown service\"}}", id);
            };
            let cmd = match op.as_str() {
                "start" => SvcCtlCommand::Start(svc),
                "stop" => SvcCtlCommand::Stop(svc),
                "restart" => SvcCtlCommand::Restart(svc),
                _ => return format!("{{\"id\":{},\"ok\":false,\"error\":\"Invalid op\"}}", id),
            };
            match SVCMGR.lock().svcctl(cmd, tick) {
                Ok(_) => format!("{{\"id\":{},\"ok\":true,\"result\":true}}", id),
                Err(e) => format!("{{\"id\":{},\"ok\":false,\"error\":\"{}\"}}", id, e),
            }
        }
        _ => format!("{{\"id\":{},\"ok\":false,\"error\":\"Unknown method\"}}", id),
    }
}
