use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use spin::Mutex;
use xenithra_protocol::caps;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcState {
    Running,
    Ready,
    Sleeping,
    Exited,
}

impl ProcState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Ready => "Ready",
            Self::Sleeping => "Sleeping",
            Self::Exited => "Exited",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessRecord {
    pub pid: u32,
    pub name: String,
    pub state: ProcState,
    pub rss_kb: u32,
    pub cpu_pct: u8,
    pub threads: u8,
    pub priority_boost: u8,
    pub caps: u32,
}

pub struct ProcessDaemon {
    next_pid: u32,
    procs: Vec<ProcessRecord>,
}

impl ProcessDaemon {
    const fn new_empty() -> Self {
        Self {
            next_pid: 1,
            procs: Vec::new(),
        }
    }

    pub fn init_system_procs(&mut self) {
        if !self.procs.is_empty() {
            return;
        }
        let seeds = [
            ("kernel_idle", ProcState::Sleeping, 512, 1, 1, 0, caps::CAP_ALL),
            ("svcmgr", ProcState::Running, 1024, 2, 1, 2, caps::CAP_ALL),
            ("iod", ProcState::Running, 640, 1, 1, 2, caps::CAP_ALL),
            ("devd", ProcState::Running, 768, 1, 1, 2, caps::CAP_VFS),
            ("netd", ProcState::Running, 1024, 1, 1, 1, caps::CAP_ALL),
            ("vfsd", ProcState::Running, 2048, 2, 2, 1, caps::CAP_VFS),
            ("ai_policyd", ProcState::Running, 4096, 4, 1, 2, caps::CAP_AI),
            ("compositor", ProcState::Running, 12288, 12, 2, 3, caps::CAP_ALL),
            ("electrond_host", ProcState::Running, 8192, 6, 4, 2, caps::CAP_ALL),
            ("ui_bridge", ProcState::Running, 1536, 3, 1, 2, caps::CAP_ALL),
        ];
        for (name, state, rss, cpu, thr, boost, c) in seeds {
            let pid = self.next_pid;
            self.next_pid += 1;
            self.procs.push(ProcessRecord {
                pid,
                name: String::from(name),
                state,
                rss_kb: rss,
                cpu_pct: cpu,
                threads: thr,
                priority_boost: boost,
                caps: c,
            });
        }
    }

    pub fn spawn(&mut self, name: &str, req_caps: u32) -> ProcessRecord {
        let pid = self.next_pid;
        self.next_pid += 1;
        let rec = ProcessRecord {
            pid,
            name: String::from(name),
            state: ProcState::Running,
            rss_kb: 2048,
            cpu_pct: 3,
            threads: 1,
            priority_boost: 1,
            caps: req_caps,
        };
        self.procs.push(rec.clone());
        rec
    }

    pub fn kill(&mut self, pid: u32) -> Result<(), &'static str> {
        if pid <= 2 {
            return Err("Cannot kill protected PID 1-2");
        }
        let p = self.procs.iter_mut().find(|p| p.pid == pid).ok_or("PID not found")?;
        p.state = ProcState::Exited;
        p.cpu_pct = 0;
        Ok(())
    }

    pub fn set_priority(&mut self, pid: u32, boost: u8) -> Result<(), &'static str> {
        let p = self.procs.iter_mut().find(|p| p.pid == pid).ok_or("PID not found")?;
        p.priority_boost = boost.min(3);
        Ok(())
    }

    pub fn list(&self) -> Vec<ProcessRecord> {
        self.procs
            .iter()
            .filter(|p| p.state != ProcState::Exited)
            .cloned()
            .collect()
    }
}

pub static PROCD: Mutex<ProcessDaemon> = Mutex::new(ProcessDaemon::new_empty());
