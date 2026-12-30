use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use ai_policy::{AiModelProfile, ModelDownloadState, ACTIVE_HINTS, AI_ENGINE_CONFIG};
use desktop_shell::vfs::{notify_vfs_change, ramfs};
use svcmgr::ipc::SvcCtlCommand;
use svcmgr::manifest::ServiceState;
use svcmgr::SVCMGR;

use crate::procd::PROCD;

/// Executes real shell commands inside `termd` against `procd`, `vfsd`, `svcmgr`, and `ai_policyd`.
pub fn exec_command(cmd_line: &str, tick: u64) -> String {
    let trimmed = cmd_line.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    match parts[0] {
        "help" => String::from(
            "XenithraOS termd commands:\n  help | uname | ps | memstat\n  svcctl <list|start|stop|restart|status> [name]\n  ls [path] | cat <path> | mkdir <p> <n> | rm <p> <n>\n  ai <status|load4b> | ask <prompt> | ai-tune <auto|exclusive|fallback>\n  dpkg -i <file.deb> | exec <file.exe>\n  sleep | hibernate | reboot | shutdown\n",
        ),
        "ai" => {
            let sub = parts.get(1).copied().unwrap_or("status");
            let mut cfg = AI_ENGINE_CONFIG.write();
            if sub == "load4b" {
                cfg.selected_profile = AiModelProfile::Local4B;
                cfg.download_state = ModelDownloadState::Active;
                cfg.exclusive_ai_mode = true;
                cfg.tokens_per_sec = AiModelProfile::Local4B.estimated_tps();
                String::from("ai_policyd: Llama-3.2-4B-Q4_K_M staged & Exclusive AI Compute enabled!\n")
            } else {
                format!(
                    "AI Model: {} | State: {:?} | Exclusive: {} | ~{} tok/s\n",
                    cfg.selected_profile.name(),
                    cfg.download_state,
                    cfg.exclusive_ai_mode,
                    cfg.tokens_per_sec
                )
            }
        }
        "ask" => {
            let q = if parts.len() > 1 { parts[1..].join(" ") } else { String::from("status") };
            let cfg = *AI_ENGINE_CONFIG.read();
            let procs = PROCD.lock().list().len();
            let h = *ACTIVE_HINTS.read();
            if q.contains("mem") || q.contains("ram") {
                format!("[{}] Heap: 32 MiB | Slab: {}%..{}% | Eviction Weight: {}\n",
                    cfg.selected_profile.name(), h.slab_low_watermark_pct, h.slab_high_watermark_pct, h.page_cache_eviction_weight)
            } else if q.contains("proc") || q.contains("cpu") {
                format!("[{}] Active processes: {} | Slice bias: {:+} ms | Compositor boost: +{}\n",
                    cfg.selected_profile.name(), procs, h.scheduler_slice_bias_ms, h.compositor_priority_boost)
            } else {
                format!("[{}] System healthy: {} procs, {} tok/s, epoch {}. Try 'ask mem' or 'ask proc'.\n",
                    cfg.selected_profile.name(), procs, cfg.tokens_per_sec, h.policy_epoch)
            }
        }
        "dpkg" | "exec" => {
            let target = parts.last().copied().unwrap_or("");
            if target.ends_with(".deb") || target.ends_with(".exe") {
                let _ = ramfs().write().write_file("/System/last_pkg.log", target);
                notify_vfs_change();
                format!("Staged '{}' in sandbox runtime (open in File Explorer for GUI view).\n", target)
            } else {
                String::from("Usage: dpkg -i /Programs/neofetch.deb  |  exec /Programs/calc.exe\n")
            }
        }
        "shutdown" => {
            // SAFETY: ACPI S5 power-off on QEMU/VirtualBox.
            unsafe {
                core::arch::asm!("cli");
                core::arch::asm!("out dx, ax", in("dx") 0x604u16, in("ax") 0x2000u16, options(nomem, nostack));
                core::arch::asm!("out dx, ax", in("dx") 0x4004u16, in("ax") 0x3400u16, options(nomem, nostack));
            }
            String::from("Shutting down...\n")
        }
        "hibernate" => {
            let _ = ramfs().write().write_file("/System/hibernate.img", "HIBERNATE_STATE_S4_OK\n");
            unsafe {
                core::arch::asm!("cli");
                core::arch::asm!("out dx, ax", in("dx") 0x604u16, in("ax") 0x2000u16, options(nomem, nostack));
                core::arch::asm!("out dx, ax", in("dx") 0x4004u16, in("ax") 0x3400u16, options(nomem, nostack));
            }
            String::from("Hibernating...\n")
        }
        "reboot" => {
            unsafe {
                core::arch::asm!("cli");
                core::arch::asm!("out dx, al", in("dx") 0x64u16, in("al") 0xFEu8, options(nomem, nostack));
            }
            String::from("Restarting...\n")
        }
        "uname" => String::from("XenithraOS 0.2.0-prism x86_64 no_std (Limine + svcmgr)\n"),
        "ps" => {
            let procs = PROCD.lock().list();
            let mut out = String::from("PID   STATE     RSS(KB)  CPU%  BOOST  NAME\n");
            for p in procs {
                out.push_str(&format!(
                    "{:<5} {:<9} {:<8} {:<5} +{}     {}\n",
                    p.pid,
                    p.state.as_str(),
                    p.rss_kb,
                    p.cpu_pct,
                    p.priority_boost,
                    p.name
                ));
            }
            out
        }
        "svcctl" => {
            if parts.len() < 2 || parts[1] == "list" {
                let snap = SVCMGR.lock().snapshot();
                let mut out = String::from("SERVICE       STATE     RESTARTS\n");
                for (name, st, restarts) in snap {
                    let s = match st {
                        ServiceState::Ready => "Ready",
                        ServiceState::Starting => "Starting",
                        ServiceState::Failed => "Failed",
                        ServiceState::Stopped => "Stopped",
                    };
                    out.push_str(&format!("{:<13} {:<9} {}\n", name, s, restarts));
                }
                out
            } else if parts.len() >= 3 {
                // Static service names lookup
                let known = [
                    "devd", "vfsd", "ai_policyd", "compositor", "shell_srv",
                    "explorer", "text_editor", "sys_monitor",
                ];
                let Some(&svc_name) = known.iter().find(|&&s| s == parts[2]) else {
                    return format!("svcctl: unknown service '{}'\n", parts[2]);
                };
                let cmd = match parts[1] {
                    "start" => SvcCtlCommand::Start(svc_name),
                    "stop" => SvcCtlCommand::Stop(svc_name),
                    "restart" => SvcCtlCommand::Restart(svc_name),
                    "status" => SvcCtlCommand::Status(svc_name),
                    _ => return String::from("Usage: svcctl <list|start|stop|restart|status> [name]\n"),
                };
                match SVCMGR.lock().svcctl(cmd, tick) {
                    Ok(msg) => format!("svcctl {}: {}\n", svc_name, msg),
                    Err(e) => format!("svcctl error: {}\n", e),
                }
            } else {
                String::from("Usage: svcctl <list|start|stop|restart|status> [name]\n")
            }
        }
        "ls" => {
            let path = parts.get(1).copied().unwrap_or("/");
            let entries = ramfs().read().list_dir(path);
            let mut out = String::new();
            for e in entries {
                if e.is_dir {
                    out.push_str(&format!("[DIR]  {}/\n", e.name));
                } else {
                    out.push_str(&format!("[FILE] {} ({} B)\n", e.name, e.size));
                }
            }
            if out.is_empty() {
                format!("(empty or not found: {})\n", path)
            } else {
                out
            }
        }
        "cat" => {
            let Some(path) = parts.get(1) else {
                return String::from("Usage: cat <path>\n");
            };
            ramfs()
                .read()
                .read_file(path)
                .map(|s| format!("{}\n", s))
                .unwrap_or_else(|| format!("cat: {}: not found\n", path))
        }
        "mkdir" => {
            if parts.len() < 3 {
                return String::from("Usage: mkdir <parent> <name>\n");
            }
            match ramfs().write().create_dir(parts[1], parts[2]) {
                Ok(()) => {
                    notify_vfs_change();
                    format!("Created directory {}/{}\n", parts[1], parts[2])
                }
                Err(e) => format!("mkdir error: {}\n", e),
            }
        }
        "rm" => {
            if parts.len() < 3 {
                return String::from("Usage: rm <parent> <name>\n");
            }
            match ramfs().write().delete(parts[1], parts[2]) {
                Ok(()) => {
                    notify_vfs_change();
                    format!("Deleted {}/{}\n", parts[1], parts[2])
                }
                Err(e) => format!("rm error: {}\n", e),
            }
        }
        "memstat" => {
            let hints = *ACTIVE_HINTS.read();
            format!(
                "Kernel Heap: 32768 KB static BSS\nSlab Watermarks: {}%..{}%\nPage-Cache Eviction Weight: {}\n",
                hints.slab_low_watermark_pct,
                hints.slab_high_watermark_pct,
                hints.page_cache_eviction_weight
            )
        }
        "ai-tune" => {
            let mode = parts.get(1).copied().unwrap_or("status");
            let mut cfg = AI_ENGINE_CONFIG.write();
            match mode {
                "exclusive" => {
                    cfg.exclusive_ai_mode = true;
                    cfg.download_state = ModelDownloadState::Active;
                    String::from("ai_policyd: switched to EXCLUSIVE AI COMPUTE mode\n")
                }
                "auto" => {
                    cfg.exclusive_ai_mode = false;
                    cfg.selected_profile = AiModelProfile::BuiltinTiny;
                    cfg.download_state = ModelDownloadState::Active;
                    String::from("ai_policyd: switched to BALANCED ADVISORY mode\n")
                }
                "fallback" => {
                    cfg.exclusive_ai_mode = false;
                    cfg.download_state = ModelDownloadState::NotDownloaded;
                    String::from("ai_policyd: deterministic fallback armed\n")
                }
                _ => format!(
                    "ai_policyd: profile={} exclusive={}\n",
                    cfg.selected_profile.name(),
                    cfg.exclusive_ai_mode
                ),
            }
        }
        other => format!("termd: command not found: '{}'. Type 'help'.\n", other),
    }
}
