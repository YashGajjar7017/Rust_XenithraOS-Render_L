/// Input events routed from PS/2 keyboard & mouse drivers to the compositor.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEventKind {
    Move,
    ButtonDown(MouseButton),
    ButtonUp(MouseButton),
    DoubleClick(MouseButton),
    Scroll(i8),
}

#[derive(Debug, Clone, Copy)]
pub struct MouseEvent {
    pub x: i32,
    pub y: i32,
    pub kind: MouseEventKind,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct KeyEvent {
    pub scancode: u8,
    pub ascii: Option<char>,
    pub pressed: bool,
    pub modifiers: KeyModifiers,
}

#[derive(Debug, Clone, Copy)]
pub enum InputEvent {
    Mouse(MouseEvent),
    Key(KeyEvent),
}
