use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

struct BrowserTab {
    title: &'static str,
    url: String,
}

/// Chrome-inspired Web3 / Local Content Browser.
/// Renders built-in cached pages (offline WebEngine mode; no NIC TCP/TLS stack yet).
pub struct BrowserApp {
    tabs: Vec<BrowserTab>,
    active_tab: usize,
    url_input: String,
    editing_url: bool,
}

impl BrowserApp {
    pub fn new() -> Self {
        Self {
            tabs: vec![
                BrowserTab {
                    title: "Xenithra Home",
                    url: String::from("https://xenithra.os"),
                },
                BrowserTab {
                    title: "AI Studio",
                    url: String::from("https://ai.xenithra.os"),
                },
            ],
            active_tab: 0,
            url_input: String::from("https://xenithra.os"),
            editing_url: false,
        }
    }

    fn navigate(&mut self, url: &str) {
        self.url_input = String::from(url);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.url = String::from(url);
            tab.title = if url.contains("ai.") {
                "AI Studio"
            } else if url.contains("store.") {
                "VulenRT Store"
            } else if url.contains("docs.") {
                "Xenithra Docs"
            } else {
                "Xenithra Home"
            };
        }
        self.editing_url = false;
    }
}

impl WindowApp for BrowserApp {
    fn title(&self) -> &str {
        "Xenithra Browser"
    }

    fn app_id(&self) -> &'static str {
        "browser"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, Color::argb(90, 14, 18, 28));

        // 1. Chrome-style Tab Strip (y: 0..32)
        canvas.fill_rect(0, 0, w, 32, Color::rgb(16, 18, 25));
        let mut tx = 8;
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active_tab;
            let bg = if active {
                Color::rgb(34, 38, 52)
            } else {
                Color::rgb(22, 25, 34)
            };
            canvas.fill_rounded_rect(tx, 4, 132, 26, 8, bg);
            canvas.draw_text(tx + 10, 12, tab.title, theme::TEXT_PRIMARY, 1);
            tx += 138;
        }
        // '+' New Tab button
        canvas.fill_rounded_rect(tx, 6, 24, 22, 6, Color::rgb(36, 40, 54));
        canvas.draw_text(tx + 8, 12, "+", theme::TEXT_PRIMARY, 1);

        // 2. Navigation + Omnibox Address Bar (y: 32..68)
        canvas.fill_rect(0, 32, w, 36, Color::rgb(34, 38, 52));
        canvas.fill_rounded_rect(8, 38, 24, 24, 6, Color::rgb(46, 52, 68));
        canvas.draw_text(16, 46, "<", theme::TEXT_PRIMARY, 1);
        canvas.fill_rounded_rect(36, 38, 24, 24, 6, Color::rgb(46, 52, 68));
        canvas.draw_text(44, 46, "R", theme::TEXT_PRIMARY, 1);

        let omni_w = (w - 80).max(100);
        canvas.fill_rounded_rect(68, 38, omni_w, 24, 12, Color::rgb(18, 20, 28));
        if self.editing_url {
            canvas.draw_rect_outline(68, 38, omni_w, 24, theme::WEB3_CYAN);
        }
        canvas.draw_text(82, 46, &self.url_input, theme::TEXT_PRIMARY, 1);

        // 3. Bookmarks Bar (y: 68..94)
        canvas.fill_rect(0, 68, w, 26, Color::rgb(28, 32, 44));
        let bookmarks = [
            (10, "Home", "https://xenithra.os"),
            (72, "AI Studio", "https://ai.xenithra.os"),
            (168, "VulenRT Store", "https://store.xenithra.os"),
            (294, "Docs", "https://docs.xenithra.os"),
        ];
        for (bx, label, _) in bookmarks {
            canvas.fill_rounded_rect(bx, 71, label.len() as i32 * 8 + 14, 20, 6, Color::rgb(40, 46, 62));
            canvas.draw_text(bx + 7, 77, label, theme::WEB3_CYAN, 1);
        }

        // 4. Page Viewport (y: 94..h)
        let cur_url = self
            .tabs
            .get(self.active_tab)
            .map(|t| t.url.as_str())
            .unwrap_or("https://xenithra.os");

        canvas.fill_rounded_rect(16, 108, w - 32, 68, 12, Color::rgb(30, 36, 54));
        if cur_url.contains("ai.") {
            canvas.draw_text(30, 122, "Xenithra AI Studio  [Local Compute]", theme::WEB3_CYAN, 2);
            canvas.draw_text(30, 150, "Manage 4B-8B quantized models in Settings -> Exclusive AI Mode.", theme::TEXT_SECONDARY, 1);
            canvas.draw_text(30, 196, "Status: Offline WebEngine Mode (No NIC TCP/TLS driver loaded)", theme::TEXT_MUTED, 1);
        } else if cur_url.contains("store.") {
            canvas.draw_text(30, 122, "VulenRT Web3 & Runtime Store", theme::WEB3_VIOLET, 2);
            canvas.draw_text(30, 150, "Available: .NET 9.0 | Python 3.13 | Node.js 22 | Electron 33", theme::TEXT_SECONDARY, 1);
            canvas.draw_text(30, 196, "Open VulenRT Package Manager from Dock to stage runtimes.", theme::TEXT_PRIMARY, 1);
        } else if cur_url.contains("docs.") {
            canvas.draw_text(30, 122, "XenithraOS Architecture Docs", theme::ACCENT, 2);
            canvas.draw_text(30, 150, "Kernel: Limine v8 + x86_64 GDT/IDT + 32MiB Heap + Cooperating Scheduler", theme::TEXT_SECONDARY, 1);
            canvas.draw_text(30, 174, "GUI: Apple Prism 2D Frosted Glass + Double-Buffered Dirty Rects", theme::TEXT_SECONDARY, 1);
        } else {
            canvas.draw_text(30, 122, "Welcome to Xenithra Web3", theme::WEB3_CYAN, 2);
            canvas.draw_text(30, 150, "Sleek Apple Prism Glass + Windows 11 Fluent Desktop Environment", theme::TEXT_SECONDARY, 1);

            // Quick cards
            let cards = [
                ("VulenRT Packages", ".NET, Python, JS, Electron", theme::WEB3_VIOLET),
                ("Local AI Engine", "4B-8B Exclusive Compute", theme::WEB3_CYAN),
                ("PE32+ Sandbox", "Inspect & Preview .exe", theme::ACCENT),
            ];
            for (i, (title, sub, col)) in cards.iter().enumerate() {
                let cx = 16 + (i as i32) * 194;
                canvas.fill_rounded_rect(cx, 192, 182, 88, 10, Color::rgb(34, 40, 56));
                canvas.fill_rounded_rect(cx + 12, 204, 10, 26, 4, *col);
                canvas.draw_text(cx + 30, 208, title, theme::TEXT_PRIMARY, 1);
                canvas.draw_text(cx + 14, 242, sub, theme::TEXT_SECONDARY, 1);
            }
        }

        let footer = format!("Cached Page: {}  |  Click bookmarks above to browse", cur_url);
        canvas.draw_text(16, h - 20, &footer, theme::TEXT_MUTED, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        match event {
            InputEvent::Key(k) if self.editing_url && k.pressed => {
                if k.scancode == 0x0E {
                    self.url_input.pop();
                    return AppAction::Redraw;
                }
                if k.scancode == 0x1C {
                    let target = self.url_input.clone();
                    self.navigate(&target);
                    return AppAction::Redraw;
                }
                if let Some(ch) = k.ascii {
                    if !ch.is_control() && self.url_input.len() < 48 {
                        self.url_input.push(ch);
                    }
                }
                AppAction::Redraw
            }
            InputEvent::Mouse(m) if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) => {
                // Tab clicks
                if m.y < 32 {
                    let mut tx = 8;
                    for i in 0..self.tabs.len() {
                        if Rect::new(tx, 4, 132, 26).contains(m.x, m.y) {
                            self.active_tab = i;
                            self.url_input = self.tabs[i].url.clone();
                            self.editing_url = false;
                            return AppAction::Redraw;
                        }
                        tx += 138;
                    }
                    if Rect::new(tx, 6, 24, 22).contains(m.x, m.y) && self.tabs.len() < 4 {
                        self.tabs.push(BrowserTab {
                            title: "New Tab",
                            url: String::from("https://xenithra.os"),
                        });
                        self.active_tab = self.tabs.len() - 1;
                        self.url_input = String::from("https://xenithra.os");
                        return AppAction::Redraw;
                    }
                    return AppAction::None;
                }

                // Omnibox click
                if m.y >= 38 && m.y < 64 && m.x >= 68 {
                    self.editing_url = true;
                    return AppAction::Redraw;
                }

                // Bookmarks bar
                if m.y >= 68 && m.y < 94 {
                    if m.x < 70 {
                        self.navigate("https://xenithra.os");
                    } else if m.x < 165 {
                        self.navigate("https://ai.xenithra.os");
                    } else if m.x < 290 {
                        self.navigate("https://store.xenithra.os");
                    } else {
                        self.navigate("https://docs.xenithra.os");
                    }
                    return AppAction::Redraw;
                }

                self.editing_url = false;
                AppAction::None
            }
            _ => AppAction::None,
        }
    }
}
