use std::collections::BTreeMap;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceConfigEntry {
    pub name: String,
    pub group: String,
    pub depends_on: Vec<String>,
    pub restart: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServicesManifest {
    pub service: Vec<ServiceConfigEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvcState {
    Stopped,
    Running,
    Failed,
}

#[derive(Debug, Clone)]
pub struct HostedService {
    pub cfg: ServiceConfigEntry,
    pub state: SvcState,
    pub restarts: u32,
}

/// Windows `svchost.exe`-style multi-service group host + `sc.exe` CLI dispatcher.
pub struct SvcHostManager {
    pub services: BTreeMap<String, HostedService>,
    pub order: Vec<String>,
}

impl SvcHostManager {
    pub fn load_from_toml(path: &str) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let parsed: ServicesManifest = toml::from_str(&raw).map_err(|e| e.to_string())?;
        let mut services = BTreeMap::new();
        for entry in parsed.service {
            services.insert(
                entry.name.clone(),
                HostedService {
                    cfg: entry,
                    state: SvcState::Stopped,
                    restarts: 0,
                },
            );
        }
        let mut mgr = Self {
            services,
            order: Vec::new(),
        };
        mgr.resolve_dag()?;
        Ok(mgr)
    }

    pub fn resolve_dag(&mut self) -> Result<(), String> {
        let mut vis = BTreeMap::new();
        let mut out = Vec::new();
        fn dfs(
            n: &str,
            svcs: &BTreeMap<String, HostedService>,
            vis: &mut BTreeMap<String, u8>,
            out: &mut Vec<String>,
        ) -> Result<(), String> {
            match vis.get(n).copied() {
                Some(2) => return Ok(()),
                Some(1) => return Err(format!("Cycle at {}", n)),
                _ => {}
            }
            vis.insert(n.to_string(), 1);
            let s = svcs.get(n).ok_or_else(|| format!("Missing dep {}", n))?;
            for d in &s.cfg.depends_on {
                dfs(d, svcs, vis, out)?;
            }
            vis.insert(n.to_string(), 2);
            out.push(n.to_string());
            Ok(())
        }
        let keys: Vec<String> = self.services.keys().cloned().collect();
        for k in keys {
            dfs(&k, &self.services, &mut vis, &mut out)?;
        }
        self.order = out;
        Ok(())
    }

    pub fn start_group(&mut self, group: Option<&str>) {
        let order = self.order.clone();
        for name in order {
            if let Some(s) = self.services.get_mut(&name) {
                if group.is_none() || group == Some(s.cfg.group.as_str()) {
                    s.state = SvcState::Running;
                }
            }
        }
    }

    /// `sc.exe`-style CLI handler (`sc query`, `sc start <svc>`, `sc stop <svc>`, `sc restart <svc>`).
    pub fn sc_cli(&mut self, args: &[&str]) -> String {
        match args.first().copied().unwrap_or("query") {
            "query" => {
                let mut out = String::from("SERVICE_NAME     GROUP      STATE    RESTARTS\n");
                for name in &self.order {
                    if let Some(s) = self.services.get(name) {
                        out.push_str(&format!(
                            "{:<16} {:<10} {:<8?} {}\n",
                            s.cfg.name, s.cfg.group, s.state, s.restarts
                        ));
                    }
                }
                out
            }
            "start" => {
                let Some(n) = args.get(1) else {
                    return String::from("Usage: sc start <service>\n");
                };
                if let Some(s) = self.services.get_mut(*n) {
                    s.state = SvcState::Running;
                    format!("[sc] {} -> RUNNING\n", n)
                } else {
                    format!("[sc] Unknown service {}\n", n)
                }
            }
            "stop" => {
                let Some(n) = args.get(1) else {
                    return String::from("Usage: sc stop <service>\n");
                };
                if let Some(s) = self.services.get_mut(*n) {
                    s.state = SvcState::Stopped;
                    format!("[sc] {} -> STOPPED\n", n)
                } else {
                    format!("[sc] Unknown service {}\n", n)
                }
            }
            "restart" => {
                let Some(n) = args.get(1) else {
                    return String::from("Usage: sc restart <service>\n");
                };
                if let Some(s) = self.services.get_mut(*n) {
                    s.restarts += 1;
                    s.state = SvcState::Running;
                    format!("[sc] {} restarted (count={})\n", n, s.restarts)
                } else {
                    format!("[sc] Unknown service {}\n", n)
                }
            }
            _ => String::from("Usage: sc <query|start|stop|restart> [service]\n"),
        }
    }
}
