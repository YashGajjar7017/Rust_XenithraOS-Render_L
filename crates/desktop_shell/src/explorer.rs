use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::{ramfs, DirEntryInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PromptMode {
    None,
    NewFolder,
    NewFile,
    Rename(String),
}

/// Interactive File Explorer wired to the in-memory RAMFS.
pub struct FileExplorerApp {
    current_path: String,
    entries: Vec<DirEntryInfo>,
    selected_idx: Option<usize>,
    view_mode: ViewMode,
    prompt_mode: PromptMode,
    prompt_buf: String,
    status_msg: String,
}

impl FileExplorerApp {
    pub fn new() -> Self {
        let mut app = Self {
            current_path: String::from("/"),
            entries: Vec::new(),
            selected_idx: None,
            view_mode: ViewMode::List,
            prompt_mode: PromptMode::None,
            prompt_buf: String::new(),
            status_msg: String::from("Ready"),
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.entries = ramfs().read().list_dir(&self.current_path);
        if let Some(idx) = self.selected_idx {
            if idx >= self.entries.len() {
                self.selected_idx = None;
            }
        }
    }

    fn navigate_to(&mut self, path: &str) {
        self.current_path = String::from(path);
        self.selected_idx = None;
        self.refresh();
    }

    fn navigate_up(&mut self) {
        if self.current_path == "/" {
            return;
        }
        if let Some(pos) = self.current_path.rfind('/') {
            if pos == 0 {
                self.navigate_to("/");
            } else {
                let parent = String::from(&self.current_path[..pos]);
                self.navigate_to(&parent);
            }
        }
    }

    fn join_path(&self, name: &str) -> String {
        if self.current_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", self.current_path, name)
        }
    }
}

impl WindowApp for FileExplorerApp {
    fn title(&self) -> &str {
        "File Explorer"
    }

    fn app_id(&self) -> &'static str {
        "explorer"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();

        // Translucent frosted glass client backdrop (preserves Kawase blur underneath)
        canvas.fill_rect(0, 0, w, 38, Color::argb(90, 255, 255, 255));
        let btns = [
            (8, "Up"),
            (46, "+Dir"),
            (96, "+File"),
            (154, "Rename"),
            (220, "Delete"),
            (286, if self.view_mode == ViewMode::List { "Grid" } else { "List" }),
        ];
        for (bx, label) in btns {
            canvas.fill_rounded_rect(bx, 6, label.len() as i32 * 8 + 14, 26, 5, Color::rgb(58, 62, 74));
            canvas.draw_text(bx + 7, 15, label, theme::TEXT_PRIMARY, 1);
        }

        // Breadcrumb bar (y: 38..68)
        canvas.fill_rect(0, 38, w, 30, Color::argb(70, 10, 14, 24));
        canvas.fill_rounded_rect(8, 42, w - 16, 22, 4, Color::argb(120, 24, 30, 46));
        canvas.draw_text(16, 49, &self.current_path, theme::TEXT_PRIMARY, 1);

        // Sidebar Quick Access (x: 0..120, y: 68..h-22)
        canvas.fill_rect(0, 68, 120, h - 90, Color::argb(85, 14, 18, 30));
        canvas.draw_text(10, 78, "Quick Access", theme::TEXT_SECONDARY, 1);
        let quick = ["/", "/Desktop", "/Documents", "/Programs", "/System"];
        for (i, q) in quick.iter().enumerate() {
            let y = 100 + (i as i32) * 26;
            if *q == self.current_path {
                canvas.fill_rounded_rect(6, y - 4, 108, 22, 4, theme::ACCENT.with_alpha(90));
            }
            canvas.draw_text(12, y + 3, q, theme::TEXT_PRIMARY, 1);
        }

        // Main file area (x: 120..w, y: 68..h-22)
        let main_x = 124;
        let main_y = 74;
        match self.view_mode {
            ViewMode::List => {
                for (i, entry) in self.entries.iter().enumerate() {
                    let ry = main_y + (i as i32) * 26;
                    if ry > h - 48 {
                        break;
                    }
                    if Some(i) == self.selected_idx {
                        canvas.fill_rounded_rect(main_x, ry, w - main_x - 8, 24, 4, theme::ACCENT.with_alpha(110));
                    }
                    let badge_c = if entry.is_dir {
                        Color::rgb(250, 198, 72)
                    } else {
                        Color::rgb(138, 180, 248)
                    };
                    canvas.fill_rounded_rect(main_x + 6, ry + 4, 14, 14, 3, badge_c);
                    canvas.draw_text(main_x + 28, ry + 8, &entry.name, theme::TEXT_PRIMARY, 1);
                    let meta = if entry.is_dir {
                        format!("{} items", entry.size)
                    } else {
                        format!("{} B", entry.size)
                    };
                    canvas.draw_text(w - 90, ry + 8, &meta, theme::TEXT_SECONDARY, 1);
                }
            }
            ViewMode::Grid => {
                let cols = ((w - main_x - 12) / 104).max(1);
                for (i, entry) in self.entries.iter().enumerate() {
                    let col = (i as i32) % cols;
                    let row = (i as i32) / cols;
                    let gx = main_x + col * 104;
                    let gy = main_y + row * 80;
                    if gy > h - 76 {
                        break;
                    }
                    if Some(i) == self.selected_idx {
                        canvas.fill_rounded_rect(gx, gy, 96, 72, 6, theme::ACCENT.with_alpha(110));
                    }
                    let badge_c = if entry.is_dir {
                        Color::rgb(250, 198, 72)
                    } else {
                        Color::rgb(138, 180, 248)
                    };
                    canvas.fill_rounded_rect(gx + 30, gy + 10, 36, 32, 6, badge_c);
                    canvas.draw_text(gx + 6, gy + 50, &entry.name, theme::TEXT_PRIMARY, 1);
                }
            }
        }

        // Inline prompt bar or status bar (bottom 24px)
        canvas.fill_rect(0, h - 24, w, 24, Color::rgb(24, 26, 32));
        if self.prompt_mode != PromptMode::None {
            let label = match &self.prompt_mode {
                PromptMode::NewFolder => "New folder: ",
                PromptMode::NewFile => "New file: ",
                PromptMode::Rename(_) => "Rename to: ",
                PromptMode::None => "",
            };
            let text = format!("{}{}_", label, self.prompt_buf);
            canvas.draw_text(8, h - 16, &text, theme::ACCENT, 1);
        } else {
            canvas.draw_text(8, h - 16, &self.status_msg, theme::TEXT_SECONDARY, 1);
        }
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        match event {
            InputEvent::Key(k) if self.prompt_mode != PromptMode::None && k.pressed => {
                if k.scancode == 0x01 {
                    self.prompt_mode = PromptMode::None;
                    self.prompt_buf.clear();
                    return AppAction::Redraw;
                }
                if k.scancode == 0x0E {
                    self.prompt_buf.pop();
                    return AppAction::Redraw;
                }
                if k.scancode == 0x1C {
                    let name = self.prompt_buf.clone();
                    let mode = core::mem::replace(&mut self.prompt_mode, PromptMode::None);
                    self.prompt_buf.clear();
                    if !name.is_empty() {
                        let res = match mode {
                            PromptMode::NewFolder => ramfs().write().create_dir(&self.current_path, &name),
                            PromptMode::NewFile => ramfs().write().create_file(&self.current_path, &name, ""),
                            PromptMode::Rename(old) => ramfs().write().rename(&self.current_path, &old, &name),
                            PromptMode::None => Ok(()),
                        };
                        self.status_msg = match res {
                            Ok(()) => String::from("Updated"),
                            Err(e) => String::from(e),
                        };
                        self.refresh();
                    }
                    return AppAction::Redraw;
                }
                if let Some(ch) = k.ascii {
                    if !ch.is_control() && ch != '/' && self.prompt_buf.len() < 24 {
                        self.prompt_buf.push(ch);
                    }
                }
                AppAction::Redraw
            }
            InputEvent::Mouse(m) => {
                if !matches!(
                    m.kind,
                    MouseEventKind::ButtonDown(MouseButton::Left)
                        | MouseEventKind::DoubleClick(MouseButton::Left)
                ) {
                    return AppAction::None;
                }

                // Toolbar buttons
                if m.y < 38 && matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
                    if Rect::new(8, 6, 30, 26).contains(m.x, m.y) {
                        self.navigate_up();
                    } else if Rect::new(46, 6, 46, 26).contains(m.x, m.y) {
                        self.prompt_mode = PromptMode::NewFolder;
                        self.prompt_buf.clear();
                    } else if Rect::new(96, 6, 54, 26).contains(m.x, m.y) {
                        self.prompt_mode = PromptMode::NewFile;
                        self.prompt_buf.clear();
                    } else if Rect::new(154, 6, 62, 26).contains(m.x, m.y) {
                        if let Some(idx) = self.selected_idx {
                            if let Some(entry) = self.entries.get(idx) {
                                self.prompt_buf = entry.name.clone();
                                self.prompt_mode = PromptMode::Rename(entry.name.clone());
                            }
                        }
                    } else if Rect::new(220, 6, 62, 26).contains(m.x, m.y) {
                        if let Some(idx) = self.selected_idx {
                            if let Some(entry) = self.entries.get(idx) {
                                let _ = ramfs().write().delete(&self.current_path, &entry.name);
                                self.selected_idx = None;
                                self.refresh();
                            }
                        }
                    } else if Rect::new(286, 6, 48, 26).contains(m.x, m.y) {
                        self.view_mode = match self.view_mode {
                            ViewMode::List => ViewMode::Grid,
                            ViewMode::Grid => ViewMode::List,
                        };
                    }
                    return AppAction::Redraw;
                }

                // Quick Access sidebar
                if m.x < 120 && m.y >= 96 {
                    let quick = ["/", "/Desktop", "/Documents", "/Programs", "/System"];
                    let idx = ((m.y - 96) / 26) as usize;
                    if let Some(path) = quick.get(idx) {
                        self.navigate_to(path);
                        return AppAction::Redraw;
                    }
                }

                // Main pane item hit-test
                if m.x >= 124 && m.y >= 74 {
                    let clicked_idx = match self.view_mode {
                        ViewMode::List => Some(((m.y - 74) / 26) as usize),
                        ViewMode::Grid => None,
                    };
                    if let Some(idx) = clicked_idx {
                        if idx < self.entries.len() {
                            let is_double = matches!(m.kind, MouseEventKind::DoubleClick(_));
                            let same_item = self.selected_idx == Some(idx);
                            self.selected_idx = Some(idx);
                            if is_double || same_item && matches!(m.kind, MouseEventKind::DoubleClick(_)) {
                                let entry = self.entries[idx].clone();
                                let full = self.join_path(&entry.name);
                                if entry.is_dir {
                                    self.navigate_to(&full);
                                } else if entry.name.ends_with(".exe") || entry.name.ends_with(".deb") {
                                    return AppAction::OpenExeFile(full);
                                } else {
                                    return AppAction::OpenTextFile(full);
                                }
                            }
                            return AppAction::Redraw;
                        }
                    }
                }
                AppAction::None
            }
            _ => AppAction::None,
        }
    }
}
