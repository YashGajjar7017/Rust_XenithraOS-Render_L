use bitflags::bitflags;

bitflags! {
    /// Explicit capability tokens granted to each service by `svcmgr`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CapabilityFlags: u32 {
        const HW_INPUT      = 1 << 0;
        const FRAMEBUFFER   = 1 << 1;
        const VFS_READ      = 1 << 2;
        const VFS_WRITE     = 1 << 3;
        const TELEMETRY_SUB = 1 << 4;
        const POLICY_HINT   = 1 << 5;
        const SURFACE_ALLOC = 1 << 6;
        const THEME_ADMIN   = 1 << 7;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartPolicy {
    Always,
    OnFailure,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Stopped,
    Starting,
    Ready,
    Failed,
}

/// Declarative service manifest used by `svcmgr` to order and supervise services.
#[derive(Debug, Clone, Copy)]
pub struct ServiceManifest {
    pub name: &'static str,
    pub depends_on: &'static [&'static str],
    pub capabilities: CapabilityFlags,
    pub restart_policy: RestartPolicy,
}
