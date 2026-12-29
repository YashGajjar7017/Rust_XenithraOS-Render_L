#![no_std]

extern crate alloc;
use alloc::string::String;

/// Capability flags checked by `ui_bridge` before dispatching privileged RPCs.
pub mod caps {
    pub const CAP_VFS: u32 = 1 << 0;
    pub const CAP_PROC: u32 = 1 << 1;
    pub const CAP_TERM: u32 = 1 << 2;
    pub const CAP_AI: u32 = 1 << 3;
    pub const CAP_SVC: u32 = 1 << 4;
    pub const CAP_ALL: u32 = CAP_VFS | CAP_PROC | CAP_TERM | CAP_AI | CAP_SVC;
}

/// Decoded RPC request from the TypeScript Prism Desktop Shell.
#[derive(Debug, Clone)]
pub enum BridgeRequest {
    Ping,
    // procd
    ProcList,
    ProcSpawn { name: String, caps: u32 },
    ProcKill { pid: u32 },
    ProcSetPriority { pid: u32, boost: u8 },
    // vfsd
    VfsListDir { path: String },
    VfsReadFile { path: String },
    VfsWriteFile { path: String, content: String },
    VfsMkdir { parent: String, name: String },
    VfsRename { parent: String, old_name: String, new_name: String },
    VfsDelete { parent: String, name: String },
    // termd
    TermExec { cmd: String },
    // ai_policyd
    AiGetStatus,
    AiSetMode { exclusive: bool, mock_enabled: bool },
    // svcmgr
    SvcList,
    SvcAction { op: String, name: String },
}
