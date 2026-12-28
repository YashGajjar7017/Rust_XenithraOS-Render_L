use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::ramfs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PkgState {
    Available,
    Installing(u8),
    Installed,
}

struct PackageEntry {
    id: &'static str,
    name: &'static str,
    version: &'static str,
    kind: &'static str,
    state: PkgState,
}

/// VulenRT Package Manager (Windows winget / runtime package manager equivalent).
/// Manages staged runtimes (.NET, Python, Node/JS, Electron, Web3 UI Kit).
pub struct VulenRtApp {
    packages: [PackageEntry; 5],
    selected: usize,
    tick_accum: u32,
    status: String,
}

impl VulenRtApp {
    pub fn new() -> Self {
        Self {
            packages: [
                PackageEntry {
                    id: "dotnet-runtime",
                    name: ".NET 9.0 Runtime (x64)",
                    version: "9.0.1",
                    kind: "CLR / Runtime",
                    state: PkgState::Available,
                },
                PackageEntry {
                    id: "python-embedded",
                    name: "Python 3.13 Embedded",
                    version: "3.13.2",
                    kind: "Interpreter",
                    state: PkgState::Available,
                },
                PackageEntry {
                    id: "nodejs-v8",
                    name: "Node.js / V8 JS Engine",
                    version: "22.12.0",
                    kind: "JS Runtime",
                    state: PkgState::Available,
                },
                PackageEntry {
                    id: "electron-web3",
                    name: "Electron Web3 Shell",
                    version: "33.2.0",
                    kind: "GUI Framework",
                    state: PkgState::Available,
                },
                PackageEntry {
                    id: "prism-web3-ui",
                    name: "Xenithra Prism Web3 UI Kit",
                    version: "1.4.0",
                    kind: "Glass Shaders",
                    state: PkgState::Installed,
                },
            ],
            selected: 0,
            tick_accum: 0,
            status: String::from("VulenRT Registry Ready (Staged Offline/RAMFS Mode)"),
        }
    }

    fn sync_db(&self) {
        let mut db = String::new();
        for p in &self.packages {
            if p.state == PkgState::Installed {
                db.push_str(&format!("{}={}\n", p.id, p.version));
            }
        }
        let _ = ramfs().write().write_file("/System/packages.db", &db);
    }
}

impl WindowApp for VulenRtApp {
    fn title(&self) -> &str {
        "VulenRT Package Manager"
    }

    fn app_id(&self) -> &'static str {
        "packages"
    }

    fn tick(&mut self) -> bool {
        self.tick_accum += 1;
        if self.tick_accum % 3 != 0 {
            return false;
        }
        let mut changed = false;
        for p in &mut self.packages {
            if let PkgState::Installing(pct) = p.state {
                let next = pct.saturating_add(15);
                if next >= 100 {
                    p.state = PkgState::Installed;
                    self.status = format!("Installed {} v{}", p.name, p.version);
                } else {
                    p.state = PkgState::Installing(next);
                }
                changed = true;
            }
        }
        if changed {
            self.sync_db();
        }
        changed
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, theme::WINDOW_BG);

        // Header
        canvas.fill_rounded_rect(12, 10, w - 24, 38, 8, theme::WINDOW_SURFACE);
        canvas.draw_text(22, 24, "VulenRT Package Manager  |  Runtimes & Web3 UI", theme::WEB3_CYAN, 1);

        for (i, pkg) in self.packages.iter().enumerate() {
            let ry = 58 + (i as i32) * 44;
            let bg = if i == self.selected {
                theme::WEB3_VIOLET.with_alpha(85)
            } else {
                Color::rgb(34, 38, 48)
            };
            canvas.fill_rounded_rect(12, ry, w - 24, 38, 6, bg);
            canvas.draw_text(22, ry + 8, pkg.name, theme::TEXT_PRIMARY, 1);
            let sub = format!("v{}  |  {}", pkg.version, pkg.kind);
            canvas.draw_text(22, ry + 22, &sub, theme::TEXT_SECONDARY, 1);

            let (btn_lbl, btn_col) = match pkg.state {
                PkgState::Available => ("Install", theme::ACCENT),
                PkgState::Installing(pct) => {
                    let bar_w = ((96 * pct as i32) / 100).max(8);
                    canvas.fill_rounded_rect(w - 122, ry + 8, 96, 22, 5, Color::rgb(22, 24, 30));
                    canvas.fill_rounded_rect(w - 122, ry + 8, bar_w, 22, 5, theme::WEB3_CYAN);
                    continue;
                }
                PkgState::Installed => ("Installed", Color::rgb(46, 148, 102)),
            };
            canvas.fill_rounded_rect(w - 122, ry + 8, 96, 22, 5, btn_col);
            canvas.draw_text(w - 108, ry + 15, btn_lbl, theme::TEXT_PRIMARY, 1);
        }

        // Status footer
        canvas.fill_rect(0, h - 24, w, 24, Color::rgb(22, 24, 30));
        canvas.draw_text(10, h - 16, &self.status, theme::TEXT_SECONDARY, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        let InputEvent::Mouse(m) = event else {
            return AppAction::None;
        };
        if !matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
            return AppAction::None;
        }

        for i in 0..self.packages.len() {
            let ry = 58 + (i as i32) * 44;
            if Rect::new(12, ry, 600, 38).contains(m.x, m.y) {
                self.selected = i;
                if m.x >= 380 {
                    match self.packages[i].state {
                        PkgState::Available => {
                            self.packages[i].state = PkgState::Installing(10);
                            self.status = format!("Staging {}...", self.packages[i].name);
                        }
                        PkgState::Installed => {
                            self.packages[i].state = PkgState::Available;
                            self.status = format!("Removed {}", self.packages[i].name);
                            self.sync_db();
                        }
                        PkgState::Installing(_) => {}
                    }
                }
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }
}
