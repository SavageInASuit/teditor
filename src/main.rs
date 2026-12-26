use std::env;
use std::error::Error;
use std::io;
use std::io::{Read, Write};
use termios::*;

use teditor::*;

const CLEAR_SCREEN: &str = "\x1b[2J";
const CLEAR_LINE: &str = "\x1b[K";
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";

struct ScreenBuffer {
    to_print: String,
}
impl ScreenBuffer {
    fn new() -> ScreenBuffer {
        ScreenBuffer {
            to_print: String::new(),
        }
    }

    fn append(&mut self, s: &str) {
        self.to_print.push_str(s);
    }

    fn flush(&mut self) {
        print!("{}", self.to_print);
        self.to_print.clear();
    }
}

fn disable_raw_mode(orig_termios: &Termios) {
    let fd = 0;
    match termios::tcsetattr(fd, TCSAFLUSH, orig_termios) {
        Ok(_) => (),
        Err(e) => die("setting termios disable raw mode", &Some(Box::new(e))),
    }
}

fn enable_raw_mode(t: &mut Termios) {
    t.c_iflag &= !(BRKINT | ICRNL | INPCK | ISTRIP | IXON);
    t.c_oflag &= !(OPOST);
    t.c_cflag &= !(CS8);
    t.c_lflag &= !(ECHO | ICANON | IEXTEN | ISIG);

    t.c_cc[VMIN] = 0;
    t.c_cc[VTIME] = 1;

    match termios::tcsetattr(0, TCSAFLUSH, t) {
        Ok(_) => (),
        Err(e) => die("setting termios raw mode", &Some(Box::new(e))),
    }
}

fn setup_terminal() -> Termios {
    let fd = 0;
    let mut t = match Termios::from_fd(fd) {
        Ok(t) => t,
        Err(e) => {
            die("getting termios", &Some(Box::new(e)));
            panic!("Shouldn't get here");
        }
    };
    let orig_termios = t;
    enable_raw_mode(&mut t);
    orig_termios
}

fn ctrl_key(key: char) -> u32 {
    key as u32 & 0x1f
}

fn is_cntrl(key: u32) -> bool {
    key < 32
}

fn die(e: &str, err: &Option<Box<dyn Error>>) {
    disable_raw_mode(&Termios::from_fd(0).unwrap());
    clear_and_reset_cursor(None);

    if let Some(err) = err.as_ref() {
        panic!("{}: {}", e, err);
    } else {
        panic!("{}", e);
    }
}

fn get_cursor_position() -> (usize, usize) {
    println!("\x1b[6n");
    let mut buf: [u8; 16] = [0; 16];
    match io::stdin().read(&mut buf) {
        Ok(_) => (),
        Err(e) => die("reading cursor position", &Some(Box::new(e))),
    }

    if buf[0] != 27 || buf[1] != 91 {
        die(
            format!("unexpected output reading cursor position: {:?}", buf).as_str(),
            &None,
        );
        (0, 0)
    } else {
        let mut row: usize = 0;
        let mut col: usize = 0;
        let mut i = 2;
        while i < buf.len() {
            if buf[i] == 59 {
                i += 1;
                break;
            }
            row = row * 10 + (buf[i] - b'0') as usize;
            i += 1;
        }
        while i < buf.len() {
            if buf[i] == 82 {
                break;
            }
            col = col * 10 + (buf[i] - b'0') as usize;
            i += 1;
        }
        (col, row)
    }
}

fn get_window_size() -> (usize, usize) {
    if let Some(size) = termsize::get() {
        (size.cols as usize, size.rows as usize)
    } else {
        print!("\x1b[999C\x1b[999B");
        get_cursor_position()
    }
}

fn toggle_cursor(sb: &mut ScreenBuffer, show: bool) {
    if show {
        sb.append(SHOW_CURSOR);
    } else {
        sb.append(HIDE_CURSOR);
    }
}

fn set_cursor_position(sb: Option<&mut ScreenBuffer>, row: usize, col: usize) {
    match sb {
        Some(sb) => sb.append(format!("\x1b[{};{}H", row, col).as_str()),
        None => print!("\x1b[{};{}H", row, col),
    }
}

fn clear_and_reset_cursor(sb: Option<&mut ScreenBuffer>) {
    if let Some(buf) = sb {
        buf.append(CLEAR_SCREEN);
        set_cursor_position(Some(buf), 1, 1);
    } else {
        print!("{}", CLEAR_SCREEN);
        set_cursor_position(None, 1, 1);
    }

    match io::stdout().flush() {
        Ok(_) => (),
        Err(e) => die(
            "flushing stdout after clear and reset cursor",
            &Some(Box::new(e)),
        ),
    }
}

fn editor_draw_rows(sb: &mut ScreenBuffer, editor: &EditorConfig) {
    let version = get_version();
    for y in 0..editor.screen_rows {
        let file_row = y + editor.row_offset;
        if y >= editor.screen_rows - editor.status_rows.len() {
            let ind = y - (editor.screen_rows - editor.status_rows.len());
            sb.append(&editor.status_rows[ind].chars);
        } else if file_row >= editor.rows.len() {
            if editor.rows.len() == 0 && y == editor.screen_rows / 3 {
                let welcome = format!("Teditor -- version {}", version);
                if welcome.len() > editor.screen_cols {
                    sb.append(&welcome[..editor.screen_cols]);
                } else {
                    let mut padding = (editor.screen_cols - welcome.len()) / 2;
                    if padding > 0 {
                        sb.append("~");
                        padding -= 1;
                        sb.append(&" ".repeat(padding));
                    }

                    sb.append(&welcome);
                }
            } else {
                sb.append("~");
            }
        } else {
            let row_len = editor.rows[file_row].render.len();
            if editor.col_offset < row_len {
                let start = editor.col_offset;
                let end = std::cmp::min(row_len, start + editor.screen_cols);
                sb.append(&editor.rows[file_row].render[start..end]);
            } else {
                sb.append("");
            }
        }
        sb.append(CLEAR_LINE);
        if y < editor.screen_rows - 1 {
            sb.append("\r\n");
        }
    }
}

fn editor_refresh_screen(editor: &mut EditorConfig, sb: &mut ScreenBuffer) {
    scroll_screen(editor);
    toggle_cursor(sb, false);
    editor.update_state();
    set_cursor_position(Some(sb), 1, 1);
    editor_draw_rows(sb, editor);
    set_cursor_position(
        Some(sb),
        (editor.cursor_y - editor.row_offset) + 1,
        (editor.r_cursor_x - editor.col_offset) + 1,
    );
    toggle_cursor(sb, true);

    match io::stdout().flush() {
        Ok(_) => (),
        Err(e) => die("flushing stdout after refresh", &Some(Box::new(e))),
    }
}

fn read_input() -> u8 {
    let mut buf = [0; 1];
    match io::stdin().read(&mut buf) {
        Ok(_) => (),
        Err(e) => die("reading input", &Some(Box::new(e))),
    }
    buf[0]
}

fn read_key() -> u32 {
    let c = read_input();
    if c == 27 {
        let c1 = read_input();
        let c2 = read_input();
        if c1 == b'[' {
            if c2 > b'0' && c2 <= b'9' {
                let c3 = read_input();
                if c3 == b'~' {
                    match c2 {
                        b'1' => return EditorKey::Home as u32,
                        b'3' => return EditorKey::Delete as u32,
                        b'4' => return EditorKey::End as u32,
                        b'5' => return EditorKey::PageUp as u32,
                        b'6' => return EditorKey::PageDown as u32,
                        b'7' => return EditorKey::Home as u32,
                        b'8' => return EditorKey::End as u32,
                        _ => (),
                    }
                }
            } else {
                match c2 {
                    b'A' => return EditorKey::Up as u32,
                    b'B' => return EditorKey::Down as u32,
                    b'C' => return EditorKey::Right as u32,
                    b'D' => return EditorKey::Left as u32,
                    b'H' => return EditorKey::Home as u32,
                    b'F' => return EditorKey::End as u32,
                    _ => (),
                }
            }
        } else if c1 == b'O' {
            match c2 {
                b'H' => return EditorKey::Home as u32,
                b'F' => return EditorKey::End as u32,
                _ => (),
            }
        }
    }
    c as u32
}

fn process_keypress(editor: &mut EditorConfig) {
    let c = read_key();

    if is_cntrl(c) && c == ctrl_key('q') {
        clear_and_reset_cursor(None);
        disable_raw_mode(&Termios::from_fd(0).unwrap());
        std::process::exit(0);
    }
    if is_cntrl(c) && c == ctrl_key('c') && editor.mode == Mode::Insert {
        editor.mode = Mode::Navigate;
    }

    if c == 0 {
        return;
    }

    if editor.mode == Mode::Navigate && let Ok(key) = EditorKey::try_from(c) {
        match key {
            EditorKey::PageUp | EditorKey::PageDown => {
                if key == EditorKey::PageUp {
                    editor.cursor_y = editor.row_offset;
                } else {
                    editor.cursor_y = editor.row_offset + editor.screen_rows - 1;
                    if editor.cursor_y > editor.rows.len() {
                        editor.cursor_y = editor.rows.len();
                    }
                }
                for _ in 0..editor.screen_rows {
                    move_cursor(editor, if key == EditorKey::PageUp { EditorKey::Up } else { EditorKey::Down });
                }
            },
            EditorKey::InsertMode => editor.mode = Mode::Insert,
            _ => move_cursor(editor, key),
        }
    } else if editor.mode == Mode::Insert {
        editor.insert_char(char::try_from(c).expect("Couldn't get char from u32"));
    }
}

fn init_editor(orig_termios: Termios) -> EditorConfig {
    let (screen_cols, screen_rows) = get_window_size();
    let mut editor = EditorConfig::new(screen_cols, screen_rows);
    editor.orig_termios = orig_termios;
    editor
}

fn main() {
    let orig_termios = setup_terminal();
    let mut editor = init_editor(orig_termios);
    let mut sb = ScreenBuffer::new();
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 &&  let Err(e) = editor_open(&mut editor, &args[1]) {
        die(
            format!("Error when trying to load file: {}", e).as_str(),
            &None,
        );
    }

    loop {
        editor_refresh_screen(&mut editor, &mut sb);
        process_keypress(&mut editor);
        sb.flush();
    }
}
