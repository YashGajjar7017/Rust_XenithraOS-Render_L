extern crate alloc;
use alloc::string::String;
use alloc::vec::Vec;

/// Typed IPC message schemas routed between services via `svcmgr` endpoints.
#[derive(Debug, Clone)]
pub enum IpcRequest {
    // devd / inputd -> compositor
    InputPoll,
    // vfsd <-> explorer / text_editor
    VfsListDir { path: String },
    VfsReadFile { path: String },
    VfsWriteFile { path: String, content: String },
    VfsWatchSeq,
    // compositor <-> app services
    CreateSurface { owner: &'static str, width: i32, height: i32 },
    CommitSurfaceDamage { surface_id: u32, x: i32, y: i32, w: i32, h: i32 },
    // shell_srv theme hot-swap
    SetTheme { dark: bool, accent_rgb: u32 },
    // svcctl RPC
    SvcCtl(SvcCtlCommand),
}

#[derive(Debug, Clone)]
pub enum IpcResponse {
    Ok,
    Err(&'static str),
    SurfaceCreated { surface_id: u32 },
    VfsContent(String),
    VfsWatch(u64),
    SvcList(Vec<(&'static str, &'static str, u32)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvcCtlCommand {
    List,
    Start(&'static str),
    Stop(&'static str),
    Restart(&'static str),
    Status(&'static str),
}
