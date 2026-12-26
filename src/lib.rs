use std::{fmt::Debug, path::PathBuf, time::Instant};
use termios::Termios;

mod style;

use style::*;

const VERSION: &str = "0.0.1";
const TAB_WIDTH: usize = 4;
const STATUS_BAR_ROWS: usize = 2;

#[derive(Debug, Clone)]
pub struct Erow {
    pub chars: String,
    pub render: String,
}

impl TryFrom<&str> for Erow {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Ok(Erow {
            chars: value.to_string(),
            render: value.to_string(),
        })
    }
}

impl Erow {
    pub fn new() -> Self {
        let mut row = Erow {
            chars: String::new(),
            render: String::new(),
        };
        row.update_render();
        row
    }

    pub fn update_render(&mut self) {
        let mut render = String::new();
        for (i, c) in self.chars.chars().enumerate() {
            // Change tab characters to spaces - these align to the next tab stop (multiple of 4)
            if c == '\t' {
                render.push(' ');
                let mut j = i + 1;
                while j % TAB_WIDTH != 0 {
                    render.push(' ');
                    j += 1;
                }
            } else {
                render.push(c);
            }
        }
        self.render = render;
    }

    pub fn insert_char(&mut self, c: char, location: usize) {
        self.chars.insert_str(location, String::from(c).as_str());
        self.update_render();
    }
}

impl Default for Erow {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    #[default]
    Navigate = 0,
    Insert = 1,
}

#[derive(Debug, Clone)]
pub struct EditorConfig {
    pub orig_termios: Termios,
    pub screen_rows: usize,
    pub screen_cols: usize,
    pub cursor_x: usize,
    pub r_cursor_x: usize,
    pub cursor_y: usize,
    pub rows: Vec<Erow>,
    pub row_offset: usize,
    pub col_offset: usize,
    pub status_rows: Vec<Erow>,
    pub file_name: Option<String>,
    pub status: Option<String>,
    pub status_time: Option<Instant>,
    pub mode: Mode,
}

impl EditorConfig {
    pub fn new(screen_cols: usize, screen_rows: usize) -> Self {
        let mut editor = EditorConfig {
            orig_termios: Termios::from_fd(0).unwrap_or_else(|_| unsafe { std::mem::zeroed() }),
            screen_rows,
            screen_cols,
            cursor_x: 0,
            r_cursor_x: 0,
            cursor_y: 0,
            rows: Vec::new(),
            row_offset: 0,
            col_offset: 0,
            status_rows: Vec::from([Erow::new(), Erow::new()]), // Jank, just add the number of rows we need
            file_name: None,
            status: None,
            status_time: None,
            mode: Mode::default(),
        };
        editor.set_status_line("HELP: Ctrl-Q to quit");

        editor
    }

    pub fn append_row(&mut self, chars: &str) {
        let mut row = Erow::try_from(chars).unwrap();
        row.update_render();
        self.rows.push(row);
    }

    pub fn set_state_line(&mut self, message: &str) {
        self.status_rows[0].chars = message.to_string();
        self.status_rows[0].update_render();
    }

    pub fn set_status_line(&mut self, message: &str) {
        self.status = Some(message.to_string());
        self.status_time = Some(Instant::now());
        self.update_status_line();
    }

    fn update_status_line(&mut self) {
        if self.status_time.is_some() && self.status.is_some() {
            if self.status_time.unwrap().elapsed().as_secs() > 5 {
                self.status_time = None;
                self.status = None;
                self.status_rows[1].chars = "".to_string();
                self.status_rows[1].update_render();
            } else {
                let message_with_time = format!("[{}s ago] - {}", self.status_time.unwrap().elapsed().as_secs(), self.status.as_ref().unwrap());
                self.status_rows[1].chars = message_with_time.to_string();
                self.status_rows[1].update_render();
            }
        }
    }

    pub fn update_state(&mut self) {
        let file = if self.file_name.is_some() {
            // Eurgh... We need to do something else here
            self.file_name.clone().unwrap()
        } else {
            String::from("[no name]")
        };

        let file_part = format!("File: {}", file.as_str());
        let lines_part = format!("Lines: {}/{}", self.cursor_y + 1, self.rows.len());
        let col_part = format!("Col: {}", self.cursor_x + 1);

        let spacing = " ".repeat(self.screen_cols - file_part.len() - 3 - lines_part.len() - col_part.len());

        self.set_state_line(&format!("{}{file_part}{spacing}{}{lines_part}{} - {}{col_part}{}", Colour::Red.escape(), Colour::Green.escape(), CLEAR, Colour::Blue.escape(), CLEAR));
        self.update_status_line();
    }

    pub fn get_row(&self, row: usize) -> Option<&Erow> {
        if row < self.rows.len() {
            Some(&self.rows[row])
        } else {
            None
        }
    }

    pub fn current_row(&self) -> Option<&Erow> {
        self.get_row(self.cursor_y)
    }

    pub fn current_row_mut(&mut self) -> Option<&mut Erow> {
        let y = self.cursor_y;
        self.rows.get_mut(y)
    }

    pub fn insert_char(&mut self, c: char) {
        if self.cursor_y == self.rows.len() {
            self.append_row("");
        }

        let cursor_x = self.cursor_x;
        self.current_row_mut().unwrap().insert_char(c, cursor_x);
        self.cursor_x += 1;
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditorKey {
    Left = 1000,
    Right = 1001,
    Up = 1002,
    Down = 1003,
    PageUp = 1004,
    PageDown = 1005,
    Home = 1006,
    End = 1007,
    Delete = 1008,
    InsertMode = 1009,
}

impl TryFrom<u32> for EditorKey {
    type Error = String;

    fn try_from(key: u32) -> Result<Self, Self::Error> {
        if let Ok(key) = u8::try_from(key) {
            match key {
                b'h' | b'D' => Ok(EditorKey::Left),
                b'l' | b'C' => Ok(EditorKey::Right),
                b'k' | b'A' => Ok(EditorKey::Up),
                b'j' | b'B' => Ok(EditorKey::Down),
                b'i' => Ok(EditorKey::InsertMode),
                _ => Err(format!("Unknown key: {}", key)),
            }
        } else {
            match key {
                x if x == EditorKey::Left as u32 => Ok(EditorKey::Left),
                x if x == EditorKey::Right as u32 => Ok(EditorKey::Right),
                x if x == EditorKey::Up as u32 => Ok(EditorKey::Up),
                x if x == EditorKey::Down as u32 => Ok(EditorKey::Down),
                _ => Err(format!("Unknown key: {}", key)),
            }
        }
    }
}

pub fn editor_open(editor: &mut EditorConfig, file_path: &str) -> Result<(), std::io::Error> {
    let path = PathBuf::from(file_path);
    let file_content = std::fs::read_to_string(path)?;
    for line in file_content.lines() {
        editor.append_row(line);
    }
    Ok(())
}

pub fn move_cursor(editor: &mut EditorConfig, key: EditorKey) {
    match key {
        EditorKey::Left => {
            if editor.cursor_x > 0 {
                editor.cursor_x -= 1;
            } else if editor.cursor_y > 0 {
                editor.cursor_y -= 1;
                editor.cursor_x = editor.current_row().unwrap().chars.len();
            }
        }
        EditorKey::Right => {
            let row: Option<&Erow> = editor.current_row();
            if row.is_some_and(|r| editor.cursor_x < r.chars.len()) {
                editor.cursor_x += 1;
            } else if editor.cursor_y < editor.rows.len() {
                editor.cursor_y += 1;
                editor.cursor_x = 0;
            }
        }
        EditorKey::Up => {
            if editor.cursor_y > 0 {
                editor.cursor_y -= 1;
            }
        }
        EditorKey::Down => {
            if editor.cursor_y < editor.rows.len() {
                editor.cursor_y += 1;
            }
        }
        EditorKey::Home => {
            editor.cursor_x = 0;
        }
        EditorKey::End => {
            let row: Option<&Erow> = editor.current_row();
            if let Some(r) = row {
                editor.cursor_x = r.chars.len();
            }
        }
        _ => (),
    }

    let row: Option<&Erow> = editor.current_row();
    if row.is_some_and(|r| editor.cursor_x > r.chars.len()) {
        editor.cursor_x = row.unwrap().chars.len();
    }
}

fn cursor_x_to_render_x(row: &Erow, cursor_x: usize) -> usize {
    let mut render_x = 0;

    for (i, c) in row.chars.chars().enumerate() {
        if i == cursor_x {
            break;
        }

        if c == '\t' {
            render_x += (TAB_WIDTH - 1) - (render_x % TAB_WIDTH);
        }
        render_x += 1;
    }

    render_x
}

pub fn scroll_screen(editor: &mut EditorConfig) {
    let content_rows = editor.screen_rows.saturating_sub(editor.status_rows.len());

    editor.r_cursor_x = 0;
    if editor.cursor_y < editor.screen_rows && editor.current_row().is_some() {
        editor.r_cursor_x = cursor_x_to_render_x(editor.current_row().unwrap(), editor.cursor_x);
    }

    if editor.cursor_y < editor.row_offset {
        editor.row_offset = editor.cursor_y;
    }
    if editor.cursor_y >= editor.row_offset + content_rows {
        editor.row_offset = editor.cursor_y - content_rows + 1;
    }
    if editor.r_cursor_x < editor.col_offset {
        editor.col_offset = editor.r_cursor_x;
    }
    if editor.r_cursor_x >= editor.col_offset + editor.screen_cols {
        editor.col_offset = editor.r_cursor_x - editor.screen_cols + 1;
    }
}

pub fn get_version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn create_editor_with_content(content: &str) -> EditorConfig {
        let mut editor = EditorConfig::new(80, 24);
        for line in content.lines() {
            editor.append_row(line);
        }
        editor
    }

    fn create_temp_file(content: &str) -> (tempfile::NamedTempFile, String) {
        let mut temp_file = tempfile::NamedTempFile::new().unwrap();
        temp_file.write_all(content.as_bytes()).unwrap();
        let path = temp_file.path().to_string_lossy().to_string();
        (temp_file, path)
    }

    #[test]
    fn test_erow_try_from() {
        let row = Erow::try_from("Hello, World!").unwrap();
        assert_eq!(row.chars, "Hello, World!");
    }

    #[test]
    fn test_editor_new() {
        let editor = EditorConfig::new(80, 24);
        assert_eq!(editor.screen_cols, 80);
        assert_eq!(editor.screen_rows, 24);
        assert_eq!(editor.cursor_x, 0);
        assert_eq!(editor.cursor_y, 0);
        assert!(editor.rows.is_empty());
    }

    #[test]
    fn test_get_row() {
        let mut editor = EditorConfig::new(80, 24);
        editor.append_row("First line");
        editor.append_row("Second line");

        assert_eq!(editor.get_row(0).unwrap().chars, "First line");
        assert_eq!(editor.get_row(1).unwrap().chars, "Second line");
        assert!(editor.get_row(2).is_none());
    }

    #[test]
    fn test_current_row() {
        let mut editor = EditorConfig::new(80, 24);
        editor.append_row("First line");
        editor.append_row("Second line");

        editor.cursor_y = 1;
        assert_eq!(editor.current_row().unwrap().chars, "Second line");
    }

    #[test]
    fn test_editor_open() {
        let content = "Line 1\nLine 2\nLine 3";
        let (temp_file, path) = create_temp_file(content);

        let mut editor = EditorConfig::new(80, 24);
        editor_open(&mut editor, &path).unwrap();

        assert_eq!(editor.rows.len(), 3);
        assert_eq!(editor.rows[0].chars, "Line 1");
        assert_eq!(editor.rows[1].chars, "Line 2");
        assert_eq!(editor.rows[2].chars, "Line 3");

        drop(temp_file);
    }

    #[test]
    fn test_editor_open_empty_file() {
        let (temp_file, path) = create_temp_file("");

        let mut editor = EditorConfig::new(80, 24);
        editor_open(&mut editor, &path).unwrap();

        assert_eq!(editor.rows.len(), 0);

        drop(temp_file);
    }

    #[test]
    fn test_editor_open_nonexistent_file() {
        let mut editor = EditorConfig::new(80, 24);
        let result = editor_open(&mut editor, "/nonexistent/file.txt");
        assert!(result.is_err());
    }

    #[test]
    fn test_editor_open_file_with_empty_lines() {
        let content = "Line 1\n\nLine 3";
        let (temp_file, path) = create_temp_file(content);

        let mut editor = EditorConfig::new(80, 24);
        editor_open(&mut editor, &path).unwrap();

        assert_eq!(editor.rows.len(), 3);
        assert_eq!(editor.rows[0].chars, "Line 1");
        assert_eq!(editor.rows[1].chars, "");
        assert_eq!(editor.rows[2].chars, "Line 3");

        drop(temp_file);
    }

    #[test]
    fn test_move_cursor_right_within_line() {
        let mut editor = create_editor_with_content("Hello");
        editor.cursor_y = 0;

        move_cursor(&mut editor, EditorKey::Right);
        assert_eq!(editor.cursor_x, 1);

        move_cursor(&mut editor, EditorKey::Right);
        assert_eq!(editor.cursor_x, 2);
    }

    #[test]
    fn test_move_cursor_right_at_line_end_wraps_to_next_line() {
        let mut editor = create_editor_with_content("Hi");
        editor.cursor_y = 0;
        editor.cursor_x = 2; // At end of "Hi" (length 2)

        move_cursor(&mut editor, EditorKey::Right);
        // Should move to next line since we're at end
        assert_eq!(editor.cursor_y, 1);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_right_not_past_last_line() {
        let mut editor = create_editor_with_content("Hi");
        editor.cursor_y = 1; // Beyond last line (0)
        editor.cursor_x = 0;

        move_cursor(&mut editor, EditorKey::Right);
        // Should not move further since we're already past the last line
        assert_eq!(editor.cursor_y, 1);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_right_at_end_of_last_line() {
        let mut editor = create_editor_with_content("Hi");
        editor.cursor_y = 0;
        editor.cursor_x = 2; // At end of line "Hi" (length 2)

        move_cursor(&mut editor, EditorKey::Right);
        // Should move to next line
        assert_eq!(editor.cursor_y, 1);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_right_wraps_to_next_line() {
        let mut editor = create_editor_with_content("Hi\nThere");
        editor.cursor_y = 0;
        editor.cursor_x = 2; // At end of "Hi"

        move_cursor(&mut editor, EditorKey::Right);
        assert_eq!(editor.cursor_y, 1);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_left_within_line() {
        let mut editor = create_editor_with_content("Hello");
        editor.cursor_y = 0;
        editor.cursor_x = 2;

        move_cursor(&mut editor, EditorKey::Left);
        assert_eq!(editor.cursor_x, 1);
    }

    #[test]
    fn test_move_cursor_left_wraps_to_previous_line() {
        let mut editor = create_editor_with_content("Hello\nWorld");
        editor.cursor_y = 1;
        editor.cursor_x = 0;

        move_cursor(&mut editor, EditorKey::Left);
        assert_eq!(editor.cursor_y, 0);
        assert_eq!(editor.cursor_x, 5); // Length of "Hello"
    }

    #[test]
    fn test_move_cursor_left_at_start_of_first_line() {
        let mut editor = create_editor_with_content("Hello");
        editor.cursor_y = 0;
        editor.cursor_x = 0;

        move_cursor(&mut editor, EditorKey::Left);
        // Should stay at 0,0
        assert_eq!(editor.cursor_y, 0);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_up() {
        let mut editor = create_editor_with_content("Line 1\nLine 2");
        editor.cursor_y = 1;

        move_cursor(&mut editor, EditorKey::Up);
        assert_eq!(editor.cursor_y, 0);
    }

    #[test]
    fn test_move_cursor_up_at_top() {
        let mut editor = create_editor_with_content("Line 1");
        editor.cursor_y = 0;

        move_cursor(&mut editor, EditorKey::Up);
        assert_eq!(editor.cursor_y, 0); // Should stay at top
    }

    #[test]
    fn test_move_cursor_down() {
        let mut editor = create_editor_with_content("Line 1\nLine 2");
        editor.cursor_y = 0;

        move_cursor(&mut editor, EditorKey::Down);
        assert_eq!(editor.cursor_y, 1);
    }

    #[test]
    fn test_move_cursor_down_not_past_last_line() {
        let mut editor = create_editor_with_content("Line 1\nLine 2");
        editor.cursor_y = 1;

        move_cursor(&mut editor, EditorKey::Down);
        // Should allow one past the last line
        assert_eq!(editor.cursor_y, 2);
    }

    #[test]
    fn test_move_cursor_down_not_more_than_one_past_last_line() {
        let mut editor = create_editor_with_content("Line 1\nLine 2");
        editor.cursor_y = 2; // One past last line (index 1)

        move_cursor(&mut editor, EditorKey::Down);
        // Should not move further
        assert_eq!(editor.cursor_y, 2);
    }

    #[test]
    fn test_move_cursor_home() {
        let mut editor = create_editor_with_content("Hello");
        editor.cursor_x = 5;

        move_cursor(&mut editor, EditorKey::Home);
        assert_eq!(editor.cursor_x, 0);
    }

    #[test]
    fn test_move_cursor_end() {
        let mut editor = EditorConfig::new(80, 24);
        editor.append_row("Short");
        editor.cursor_y = 0;
        editor.cursor_x = 0;

        move_cursor(&mut editor, EditorKey::End);
        // End sets cursor to screen_cols - 1, but then gets clamped to line length
        assert_eq!(editor.cursor_x, 5); // Length of "Short"

        editor.append_row("S".repeat(100).as_str());
        editor.cursor_y = 0;
        editor.cursor_x = 0;
        move_cursor(&mut editor, EditorKey::Down);
        move_cursor(&mut editor, EditorKey::End);
        // End sets cursor to screen_cols - 1, but then gets clamped to line length
        assert_eq!(editor.cursor_x, 100); // Length of "S" (zero-based + 1)
        scroll_screen(&mut editor);
        assert_eq!(editor.col_offset, 21); // 20 more than the screen width + 1
    }

    #[test]
    fn test_cursor_clamped_to_line_end() {
        let mut editor = create_editor_with_content("Hi\nLonger line here");
        editor.cursor_y = 0;
        editor.cursor_x = 2; // At end of "Hi"

        move_cursor(&mut editor, EditorKey::Down);
        // After moving down, cursor_x should be clamped to line length
        assert_eq!(editor.cursor_x, 2);
        assert_eq!(editor.cursor_y, 1);
    }

    #[test]
    fn test_scroll_screen_row_offset() {
        let mut editor = EditorConfig::new(80, 10);
        // Fill with more rows than screen can show
        for i in 0..20 {
            editor.append_row(format!("Line {}", i).as_str());
        }
        editor.row_offset = 0;
        editor.cursor_y = 15;

        scroll_screen(&mut editor);
        // Cursor should be visible, so row_offset should adjust
        assert!(editor.row_offset > 0);
    }

    #[test]
    fn test_editor_key_try_from() {
        assert_eq!(EditorKey::try_from(b'h' as u32).unwrap(), EditorKey::Left);
        assert_eq!(EditorKey::try_from(b'l' as u32).unwrap(), EditorKey::Right);
        assert_eq!(EditorKey::try_from(b'k' as u32).unwrap(), EditorKey::Up);
        assert_eq!(EditorKey::try_from(b'j' as u32).unwrap(), EditorKey::Down);

        assert_eq!(
            EditorKey::try_from(EditorKey::Left as u32).unwrap(),
            EditorKey::Left
        );
        assert_eq!(
            EditorKey::try_from(EditorKey::Right as u32).unwrap(),
            EditorKey::Right
        );
    }

    #[test]
    fn test_log() {
        let mut editor = EditorConfig::new(80, 24);
        // status_rows starts with 1 initial status row
        editor.set_state_line("Message 1");

        assert_eq!(editor.status_rows.len(), STATUS_BAR_ROWS);
        assert_eq!(editor.status_rows[0].chars, "Message 1");
    }

    #[test]
    fn test_tab_renders_as_spaces() {
        let mut editor = EditorConfig::new(80, 24);
        editor.append_row("\t");
        assert_eq!(editor.current_row().unwrap().render, "    ");
        move_cursor(&mut editor, EditorKey::Down);
        editor.append_row("Hello\tWorld");
        assert_eq!(editor.current_row().unwrap().render, "Hello   World");
    }

    #[test]
    fn test_render_cursor_skips_tabs() {
        let mut editor = EditorConfig::new(80, 24);
        editor.append_row("A\tB");

        move_cursor(&mut editor, EditorKey::Right);
        move_cursor(&mut editor, EditorKey::Right);
        scroll_screen(&mut editor);
        assert_eq!(editor.cursor_x, 2);
        assert_eq!(editor.r_cursor_x, 4);
    }
}
