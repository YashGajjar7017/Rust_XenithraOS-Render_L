use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Deserialize)]
pub struct AiModelConfig {
    pub repo: String,
    pub filename: String,
    pub sha256: String,
    pub offline_only: bool,
    pub n_gpu_layers: u32,
    pub n_ctx: u32,
    pub vram_budget_mb: u32,
    pub cache_dir: String,
}

impl Default for AiModelConfig {
    fn default() -> Self {
        Self {
            repo: String::from("Qwen/Qwen2.5-0.5B-Instruct-GGUF"),
            filename: String::from("qwen2.5-0.5b-instruct-q4_k_m.gguf"),
            sha256: String::new(),
            offline_only: false,
            n_gpu_layers: 99,
            n_ctx: 4096,
            vram_budget_mb: 4096,
            cache_dir: String::from("models"),
        }
    }
}

impl AiModelConfig {
    pub fn load(path: &str) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn cached_path(&self) -> PathBuf {
        PathBuf::from(&self.cache_dir)
            .join(&self.repo)
            .join(&self.filename)
    }
}

#[derive(Debug, Clone)]
pub enum ModelStatus {
    CheckingCache,
    Downloading { downloaded_bytes: u64, total_bytes: u64 },
    VerifyingSha256,
    LoadedGguf {
        version: u32,
        tensor_count: u64,
        kv_count: u64,
        n_gpu_layers: u32,
        sha256_prefix: String,
    },
    HeuristicFallback {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct GgufHeader {
    pub version: u32,
    pub tensor_count: u64,
    pub kv_count: u64,
}

/// Parses a GGUF v2/v3 binary header (`magic = "GGUF"`).
pub fn parse_gguf_header(path: &Path) -> Result<GgufHeader, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 24];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    if &buf[0..4] != b"GGUF" {
        return Err(String::from("Invalid GGUF magic header"));
    }
    let version = u32::from_le_bytes(buf[4..8].try_into().unwrap());
    let tensor_count = u64::from_le_bytes(buf[8..16].try_into().unwrap());
    let kv_count = u64::from_le_bytes(buf[16..24].try_into().unwrap());
    Ok(GgufHeader {
        version,
        tensor_count,
        kv_count,
    })
}

pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hex::encode(hasher.finalize());
    if !expected_hex.is_empty() && !digest.eq_ignore_ascii_case(expected_hex) {
        return Err(format!("SHA-256 mismatch: got {}", digest));
    }
    Ok(digest)
}

/// Downloads `.gguf` from Hugging Face Hub with HTTP Range resume & optional `HF_TOKEN`.
pub fn download_from_hf(
    cfg: &AiModelConfig,
    dest: &Path,
    status: &Arc<RwLock<ModelStatus>>,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let part_path = dest.with_extension("gguf.part");
    let existing = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        cfg.repo, cfg.filename
    );
    let mut req = ureq::get(&url);
    if existing > 0 {
        req = req.set("Range", &format!("bytes={}-", existing));
    }
    if let Ok(token) = std::env::var("HF_TOKEN") {
        if !token.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", token));
        }
    }

    let resp = req.call().map_err(|e| format!("HF download failed: {}", e))?;
    let content_len: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let total = existing + content_len;

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .open(&part_path)
        .map_err(|e| e.to_string())?;
    file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;

    let mut reader = resp.into_reader();
    let mut buf = [0u8; 65536];
    let mut downloaded = existing;

    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        *status.write().unwrap() = ModelStatus::Downloading {
            downloaded_bytes: downloaded,
            total_bytes: total,
        };
    }

    fs::rename(&part_path, dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// Spawns `ai_modeld` on a background thread (never blocks `dwm_compositor` vsync).
pub fn spawn_ai_service(cfg: AiModelConfig) -> Arc<RwLock<ModelStatus>> {
    let status = Arc::new(RwLock::new(ModelStatus::CheckingCache));
    let st_clone = Arc::clone(&status);

    std::thread::spawn(move || {
        let path = cfg.cached_path();
        if !path.exists() {
            if cfg.offline_only {
                *st_clone.write().unwrap() = ModelStatus::HeuristicFallback {
                    reason: String::from("offline_only=true and model not cached"),
                };
                return;
            }
            if let Err(e) = download_from_hf(&cfg, &path, &st_clone) {
                *st_clone.write().unwrap() = ModelStatus::HeuristicFallback { reason: e };
                return;
            }
        }

        *st_clone.write().unwrap() = ModelStatus::VerifyingSha256;
        let digest = match verify_sha256(&path, &cfg.sha256) {
            Ok(d) => d,
            Err(e) => {
                *st_clone.write().unwrap() = ModelStatus::HeuristicFallback { reason: e };
                return;
            }
        };

        match parse_gguf_header(&path) {
            Ok(hdr) => {
                #[cfg(feature = "llama-gpu")]
                {
                    let _backend = llama_cpp_2::llama_backend::LlamaBackend::init();
                }
                *st_clone.write().unwrap() = ModelStatus::LoadedGguf {
                    version: hdr.version,
                    tensor_count: hdr.tensor_count,
                    kv_count: hdr.kv_count,
                    n_gpu_layers: cfg.n_gpu_layers,
                    sha256_prefix: digest.chars().take(12).collect(),
                };
            }
            Err(e) => {
                *st_clone.write().unwrap() = ModelStatus::HeuristicFallback { reason: e };
            }
        }
    });

    status
}
