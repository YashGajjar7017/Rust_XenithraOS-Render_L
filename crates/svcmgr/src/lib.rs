#![no_std]

extern crate alloc;

pub mod ipc;
pub mod manifest;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use spin::Mutex;

use crate::ipc::SvcCtlCommand;
use crate::manifest::{CapabilityFlags, RestartPolicy, ServiceManifest, ServiceState};

pub type ServiceStartFn = fn() -> Result<(), &'static str>;

pub struct ManagedService {
    pub manifest: ServiceManifest,
    pub state: ServiceState,
    pub restarts: u32,
    pub last_heartbeat_tick: u64,
    start_fn: Option<ServiceStartFn>,
}

/// Central Service Manager (`svcmgr`) providing topological dependency ordering,
/// capability checks, readiness handshakes, crash recovery, and `svcctl` RPC.
pub struct ServiceManager {
    services: BTreeMap<&'static str, ManagedService>,
    boot_order: Vec<&'static str>,
}

impl ServiceManager {
    pub const fn new() -> Self {
        Self {
            services: BTreeMap::new(),
            boot_order: Vec::new(),
        }
    }

    pub fn register(&mut self, manifest: ServiceManifest, start_fn: Option<ServiceStartFn>) {
        self.services.insert(
            manifest.name,
            ManagedService {
                manifest,
                state: ServiceState::Stopped,
                restarts: 0,
                last_heartbeat_tick: 0,
                start_fn,
            },
        );
    }

    /// Computes topological boot order respecting `depends_on` edges.
    pub fn resolve_order(&mut self) -> Result<&[&'static str], &'static str> {
        let mut order = Vec::with_capacity(self.services.len());
        let mut visited: BTreeMap<&'static str, u8> = BTreeMap::new(); // 1=visiting, 2=done

        fn visit(
            name: &'static str,
            services: &BTreeMap<&'static str, ManagedService>,
            visited: &mut BTreeMap<&'static str, u8>,
            order: &mut Vec<&'static str>,
        ) -> Result<(), &'static str> {
            match visited.get(name).copied() {
                Some(2) => return Ok(()),
                Some(1) => return Err("Cyclic service dependency"),
                _ => {}
            }
            visited.insert(name, 1);
            let svc = services.get(name).ok_or("Missing dependency")?;
            for &dep in svc.manifest.depends_on {
                visit(dep, services, visited, order)?;
            }
            visited.insert(name, 2);
            order.push(name);
            Ok(())
        }

        let keys: Vec<&'static str> = self.services.keys().copied().collect();
        for k in keys {
            visit(k, &self.services, &mut visited, &mut order)?;
        }
        self.boot_order = order;
        Ok(&self.boot_order)
    }

    pub fn start_all(&mut self, tick: u64) -> Result<(), &'static str> {
        if self.boot_order.is_empty() {
            self.resolve_order()?;
        }
        let order = self.boot_order.clone();
        for name in order {
            self.start_service(name, tick)?;
        }
        Ok(())
    }

    pub fn start_service(&mut self, name: &'static str, tick: u64) -> Result<(), &'static str> {
        let deps = self
            .services
            .get(name)
            .ok_or("Unknown service")?
            .manifest
            .depends_on;
        for &dep in deps {
            let dep_state = self
                .services
                .get(dep)
                .map(|s| s.state)
                .unwrap_or(ServiceState::Stopped);
            if dep_state != ServiceState::Ready {
                return Err("Dependency not ready");
            }
        }

        let svc = self.services.get_mut(name).ok_or("Unknown service")?;
        svc.state = ServiceState::Starting;
        if let Some(f) = svc.start_fn {
            if let Err(e) = f() {
                svc.state = ServiceState::Failed;
                return Err(e);
            }
        }
        svc.state = ServiceState::Ready;
        svc.last_heartbeat_tick = tick;
        Ok(())
    }

    pub fn stop_service(&mut self, name: &'static str) -> Result<(), &'static str> {
        let svc = self.services.get_mut(name).ok_or("Unknown service")?;
        svc.state = ServiceState::Stopped;
        Ok(())
    }

    pub fn report_crash(&mut self, name: &'static str) {
        if let Some(svc) = self.services.get_mut(name) {
            svc.state = ServiceState::Failed;
        }
    }

    /// Supervises failed services and restarts them according to `RestartPolicy`.
    pub fn supervise_tick(&mut self, tick: u64) {
        let names: Vec<&'static str> = self.boot_order.clone();
        for name in names {
            let should_restart = if let Some(svc) = self.services.get(name) {
                matches!(svc.state, ServiceState::Failed)
                    && matches!(svc.manifest.restart_policy, RestartPolicy::Always | RestartPolicy::OnFailure)
            } else {
                false
            };
            if should_restart {
                if let Some(svc) = self.services.get_mut(name) {
                    svc.restarts = svc.restarts.saturating_add(1);
                }
                let _ = self.start_service(name, tick);
            }
        }
    }

    pub fn check_capability(&self, name: &'static str, cap: CapabilityFlags) -> bool {
        self.services
            .get(name)
            .map(|s| s.state == ServiceState::Ready && s.manifest.capabilities.contains(cap))
            .unwrap_or(false)
    }

    pub fn svcctl(&mut self, cmd: SvcCtlCommand, tick: u64) -> Result<&'static str, &'static str> {
        match cmd {
            SvcCtlCommand::List => Ok("Listed"),
            SvcCtlCommand::Start(n) => {
                self.start_service(n, tick)?;
                Ok("Started")
            }
            SvcCtlCommand::Stop(n) => {
                self.stop_service(n)?;
                Ok("Stopped")
            }
            SvcCtlCommand::Restart(n) => {
                self.stop_service(n)?;
                if let Some(s) = self.services.get_mut(n) {
                    s.restarts = s.restarts.saturating_add(1);
                }
                self.start_service(n, tick)?;
                Ok("Restarted")
            }
            SvcCtlCommand::Status(n) => match self.services.get(n).map(|s| s.state) {
                Some(ServiceState::Ready) => Ok("Ready"),
                Some(ServiceState::Starting) => Ok("Starting"),
                Some(ServiceState::Failed) => Ok("Failed"),
                Some(ServiceState::Stopped) => Ok("Stopped"),
                None => Err("Unknown service"),
            },
        }
    }

    pub fn snapshot(&self) -> Vec<(&'static str, ServiceState, u32)> {
        self.boot_order
            .iter()
            .filter_map(|&name| self.services.get(name).map(|s| (name, s.state, s.restarts)))
            .collect()
    }
}

pub static SVCMGR: Mutex<ServiceManager> = Mutex::new(ServiceManager::new());

/// Standard OS service manifests for XenithraOS (I/O, VFS, AI, Compositor, Electron/Vite Bridge).
pub fn register_core_services() {
    let mut mgr = SVCMGR.lock();
    mgr.register(
        ServiceManifest {
            name: "iod",
            depends_on: &[],
            capabilities: CapabilityFlags::HW_INPUT,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "devd",
            depends_on: &["iod"],
            capabilities: CapabilityFlags::HW_INPUT,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "netd",
            depends_on: &["iod"],
            capabilities: CapabilityFlags::TELEMETRY_SUB,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "vfsd",
            depends_on: &["devd"],
            capabilities: CapabilityFlags::VFS_READ | CapabilityFlags::VFS_WRITE,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "ai_policyd",
            depends_on: &["devd"],
            capabilities: CapabilityFlags::TELEMETRY_SUB | CapabilityFlags::POLICY_HINT,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "compositor",
            depends_on: &["devd"],
            capabilities: CapabilityFlags::FRAMEBUFFER | CapabilityFlags::SURFACE_ALLOC,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "shell_srv",
            depends_on: &["compositor", "vfsd"],
            capabilities: CapabilityFlags::SURFACE_ALLOC | CapabilityFlags::THEME_ADMIN,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "electrond",
            depends_on: &["iod", "netd", "vfsd", "ai_policyd"],
            capabilities: CapabilityFlags::SURFACE_ALLOC | CapabilityFlags::VFS_READ | CapabilityFlags::POLICY_HINT,
            restart_policy: RestartPolicy::Always,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "explorer",
            depends_on: &["compositor", "vfsd", "shell_srv"],
            capabilities: CapabilityFlags::SURFACE_ALLOC | CapabilityFlags::VFS_READ | CapabilityFlags::VFS_WRITE,
            restart_policy: RestartPolicy::OnFailure,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "text_editor",
            depends_on: &["compositor", "vfsd"],
            capabilities: CapabilityFlags::SURFACE_ALLOC | CapabilityFlags::VFS_READ | CapabilityFlags::VFS_WRITE,
            restart_policy: RestartPolicy::OnFailure,
        },
        None,
    );
    mgr.register(
        ServiceManifest {
            name: "sys_monitor",
            depends_on: &["compositor", "ai_policyd"],
            capabilities: CapabilityFlags::SURFACE_ALLOC | CapabilityFlags::TELEMETRY_SUB,
            restart_policy: RestartPolicy::OnFailure,
        },
        None,
    );
    let _ = mgr.resolve_order();
}
