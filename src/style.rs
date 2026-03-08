pub const CLEAR: &str = "\x1b[m";

#[repr(u8)]
#[derive(Clone)]
pub enum Colour {
    Red = 31,
    Green = 32,
    Blue = 34,
}

impl Colour {
    pub fn escape(self) -> String {
        format!("\x1b[{}m", self as u8)
    }
}
