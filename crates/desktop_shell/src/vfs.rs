use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::{Once, RwLock};

#[derive(Debug, Clone)]
pub enum VfsNode {
    Dir(BTreeMap<String, VfsNode>),
    File(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: usize,
}

/// Simple hierarchical in-memory RAMFS for File Explorer & Notepad.
pub struct RamFs {
    root: VfsNode,
}

impl RamFs {
    pub fn new_seeded() -> Self {
        let mut root_map = BTreeMap::new();

        let mut desktop = BTreeMap::new();
        desktop.insert(
            String::from("notes.txt"),
            VfsNode::File(String::from(
                "XenithraOS Desktop Notes\n- Alt+Tab switches windows\n- Drag titlebars to edges to snap\n",
            )),
        );

        let mut docs = BTreeMap::new();
        docs.insert(
            String::from("welcome.txt"),
            VfsNode::File(String::from(
                "Welcome to XenithraOS!\nThis is a no_std x86_64 OS with a Fluent compositor\nand decoupled AI-assisted memory/scheduler hints.\n",
            )),
        );
        docs.insert(
            String::from("architecture.txt"),
            VfsNode::File(String::from(
                "Crates:\n1. kernel (Limine, GDT/IDT, APIC, VMM, Scheduler)\n2. compositor (Double-buffered FB, Fluent UI)\n3. desktop_shell (Explorer, Notepad, AI Monitor)\n4. ai_policy (Lock-free ring + bounded hints)\n",
            )),
        );

        let mut sys = BTreeMap::new();
        sys.insert(
            String::from("ai_weights.bin"),
            VfsNode::File(String::from("[PLACEHOLDER: Quantized Q8.8 Policy Weights]")),
        );

        let mut programs = BTreeMap::new();
        programs.insert(
            String::from("calc.exe"),
            VfsNode::File(String::from("MZ PE32+ Xenithra Calculator Sandbox")),
        );
        programs.insert(
            String::from("hello_win32.exe"),
            VfsNode::File(String::from("MZ PE32+ Hello Win32 GUI Preview")),
        );
        programs.insert(
            String::from("neofetch.deb"),
            VfsNode::File(String::from("!<arch>\nPackage: neofetch\nVersion: 7.1.0\nArchitecture: amd64\n")),
        );
        programs.insert(
            String::from("vscode_setup.deb"),
            VfsNode::File(String::from("!<arch>\nPackage: code\nVersion: 1.96.0\nArchitecture: amd64\n")),
        );

        root_map.insert(String::from("Desktop"), VfsNode::Dir(desktop));
        root_map.insert(String::from("Documents"), VfsNode::Dir(docs));
        root_map.insert(String::from("Programs"), VfsNode::Dir(programs));
        root_map.insert(String::from("System"), VfsNode::Dir(sys));

        Self {
            root: VfsNode::Dir(root_map),
        }
    }

    fn split_path(path: &str) -> Vec<&str> {
        path.split('/').filter(|s| !s.is_empty()).collect()
    }

    fn get_dir_mut(&mut self, path: &str) -> Option<&mut BTreeMap<String, VfsNode>> {
        let mut cur = &mut self.root;
        for part in Self::split_path(path) {
            match cur {
                VfsNode::Dir(map) => {
                    cur = map.get_mut(part)?;
                }
                VfsNode::File(_) => return None,
            }
        }
        match cur {
            VfsNode::Dir(map) => Some(map),
            VfsNode::File(_) => None,
        }
    }

    fn get_dir(&self, path: &str) -> Option<&BTreeMap<String, VfsNode>> {
        let mut cur = &self.root;
        for part in Self::split_path(path) {
            match cur {
                VfsNode::Dir(map) => {
                    cur = map.get(part)?;
                }
                VfsNode::File(_) => return None,
            }
        }
        match cur {
            VfsNode::Dir(map) => Some(map),
            VfsNode::File(_) => None,
        }
    }

    pub fn list_dir(&self, path: &str) -> Vec<DirEntryInfo> {
        let Some(dir) = self.get_dir(path) else {
            return Vec::new();
        };
        let mut out: Vec<DirEntryInfo> = dir
            .iter()
            .map(|(name, node)| match node {
                VfsNode::Dir(children) => DirEntryInfo {
                    name: name.clone(),
                    is_dir: true,
                    size: children.len(),
                },
                VfsNode::File(content) => DirEntryInfo {
                    name: name.clone(),
                    is_dir: false,
                    size: content.len(),
                },
            })
            .collect();
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
        out
    }

    pub fn create_dir(&mut self, parent: &str, name: &str) -> Result<(), &'static str> {
        let dir = self.get_dir_mut(parent).ok_or("Parent not found")?;
        if dir.contains_key(name) {
            return Err("Already exists");
        }
        dir.insert(String::from(name), VfsNode::Dir(BTreeMap::new()));
        Ok(())
    }

    pub fn create_file(&mut self, parent: &str, name: &str, content: &str) -> Result<(), &'static str> {
        let dir = self.get_dir_mut(parent).ok_or("Parent not found")?;
        if dir.contains_key(name) {
            return Err("Already exists");
        }
        dir.insert(String::from(name), VfsNode::File(String::from(content)));
        Ok(())
    }

    pub fn read_file(&self, full_path: &str) -> Option<String> {
        let parts = Self::split_path(full_path);
        let (file_name, parent_parts) = parts.split_last()?;
        let parent_path = format!("/{}", parent_parts.join("/"));
        let dir = self.get_dir(&parent_path)?;
        match dir.get(*file_name)? {
            VfsNode::File(s) => Some(s.clone()),
            VfsNode::Dir(_) => None,
        }
    }

    pub fn write_file(&mut self, full_path: &str, content: &str) -> Result<(), &'static str> {
        let parts = Self::split_path(full_path);
        let (file_name, parent_parts) = parts.split_last().ok_or("Invalid path")?;
        let parent_path = format!("/{}", parent_parts.join("/"));
        let dir = self.get_dir_mut(&parent_path).ok_or("Parent not found")?;
        dir.insert(String::from(*file_name), VfsNode::File(String::from(content)));
        Ok(())
    }

    pub fn rename(&mut self, parent: &str, old_name: &str, new_name: &str) -> Result<(), &'static str> {
        if new_name.is_empty() || old_name == new_name {
            return Err("Invalid name");
        }
        let dir = self.get_dir_mut(parent).ok_or("Parent not found")?;
        if dir.contains_key(new_name) {
            return Err("Target name already exists");
        }
        let node = dir.remove(old_name).ok_or("Entry not found")?;
        dir.insert(String::from(new_name), node);
        Ok(())
    }

    pub fn delete(&mut self, parent: &str, name: &str) -> Result<(), &'static str> {
        let dir = self.get_dir_mut(parent).ok_or("Parent not found")?;
        dir.remove(name).ok_or("Entry not found")?;
        Ok(())
    }
}

static GLOBAL_RAMFS: Once<RwLock<RamFs>> = Once::new();
static VFSD_WATCH_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn ramfs() -> &'static RwLock<RamFs> {
    GLOBAL_RAMFS.call_once(|| RwLock::new(RamFs::new_seeded()))
}

pub fn notify_vfs_change() {
    VFSD_WATCH_SEQ.fetch_add(1, Ordering::Relaxed);
}

pub fn vfsd_watch_seq() -> u64 {
    VFSD_WATCH_SEQ.load(Ordering::Relaxed)
}
