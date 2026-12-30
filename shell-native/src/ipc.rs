use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: usize,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub state: String,
    pub rss_kb: u32,
    pub cpu_pct: u8,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct SvcEntry {
    pub name: String,
    pub state: String,
    pub restarts: u32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct AiStatus {
    pub exclusive_ai_mode: bool,
    pub fallback_active: bool,
    pub model_name: String,
    pub tokens_per_sec: u32,
    pub epoch: u64,
    pub inference_us: u32,
    pub eviction_weight: u8,
    pub ring_dropped: u64,
}

#[derive(Serialize)]
struct RpcReq<'a> {
    id: u64,
    method: &'a str,
    caps: u32,
    #[serde(flatten)]
    params: Value,
}

#[derive(Deserialize)]
struct RpcResp {
    #[allow(dead_code)]
    id: u64,
    ok: bool,
    result: Option<Value>,
    error: Option<String>,
}

/// Direct UNIX-socket client to QEMU COM2 `ui_bridge` (`/tmp/xenithra-ui.sock`).
pub struct IpcBridgeClient {
    sock_path: String,
    stream: Mutex<Option<UnixStream>>,
    next_id: AtomicU64,
}

impl IpcBridgeClient {
    pub fn new(sock_path: &str) -> Self {
        Self {
            sock_path: String::from(sock_path),
            stream: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    #[allow(dead_code)]
    pub fn is_connected(&self) -> bool {
        self.stream.lock().unwrap().is_some()
    }

    pub fn try_connect(&self) -> bool {
        let mut guard = self.stream.lock().unwrap();
        if guard.is_some() {
            return true;
        }
        if let Ok(s) = UnixStream::connect(&self.sock_path) {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(800)));
            *guard = Some(s);
            return true;
        }
        false
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let mut guard = self.stream.lock().unwrap();
        if guard.is_none() {
            if let Ok(s) = UnixStream::connect(&self.sock_path) {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(800)));
                *guard = Some(s);
            } else {
                return Err(String::from("ipc_bridge disconnected"));
            }
        }
        let stream = guard.as_mut().unwrap();
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = RpcReq {
            id,
            method,
            caps: 0x1F, // CAP_ALL
            params,
        };
        let line = serde_json::to_string(&req).map_err(|e| e.to_string())? + "\n";
        if let Err(e) = stream.write_all(line.as_bytes()) {
            *guard = None;
            return Err(e.to_string());
        }
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut resp_line = String::new();
        if let Err(e) = reader.read_line(&mut resp_line) {
            *guard = None;
            return Err(e.to_string());
        }
        let resp: RpcResp = serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())?;
        if resp.ok {
            Ok(resp.result.unwrap_or(Value::Null))
        } else {
            Err(resp.error.unwrap_or_else(|| String::from("IPC error")))
        }
    }
}
