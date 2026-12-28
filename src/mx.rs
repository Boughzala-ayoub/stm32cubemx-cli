//! The line to STM32CubeMX. A small Java helper (src/java) runs inside CubeMX: it reads the screen and gives
//! CubeMX clicks and keys as Java events. The user's mouse and keyboard are never touched, and nothing here
//! depends on the operating system.

use crate::{check::Names, setup::Mx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Command, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};

const HELPER: &[u8] = include_bytes!("java/helper.jar");
/// Changes whenever the program and the helper could misunderstand each other. The same text is in MxHelper.java.
const VERSION: &str = "3.13";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }
    pub fn cx(&self) -> i32 {
        self.x + self.width / 2
    }
    pub fn cy(&self) -> i32 {
        self.y + self.height / 2
    }
}

/// One thing on the screen: a button, a field, a table cell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct El {
    pub role: String,
    pub name: String,
    pub value: String,
    pub states: Vec<String>,
    pub rect: Rect,
    pub row: i32,
    pub col: i32,
    pub col_header: String,
    pub row_label: String,
    pub checked_state: String,
    pub items: Vec<String>,
}

impl El {
    pub fn is(&self, state: &str) -> bool {
        self.states.iter().any(|s| s == state)
    }
}

/// A table cell with the values of its model, also when it is scrolled out of view.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Cell {
    pub col_header: String,
    pub role: String,
    pub name: String,
    pub value: String,
    pub text: String,
    pub checked_state: String,
    pub editable: bool,
    pub selected: bool,
    pub screen_y: i32,
    /// Its table, as a number of the helper, and its place in there.
    pub table: i32,
    pub row: i32,
    pub col: i32,
}

impl Cell {
    pub fn label(&self) -> &str {
        first(&[&self.text, &self.name])
    }
    pub fn title(&self) -> &str {
        first(&[&self.name, &self.text])
    }
    pub fn shown(&self) -> &str {
        if self.role == "check box" { &self.checked_state } else { first(&[&self.value, &self.name, &self.text]) }
    }
    pub fn read(&self) -> &str {
        first(&[&self.name, &self.value, &self.text])
    }
}

pub fn first<'a>(options: &[&'a str]) -> &'a str {
    options.iter().find(|o| !o.is_empty()).copied().unwrap_or("")
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Table {
    pub table_rect: Rect,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Win {
    pub title: String,
    pub is_dialog: bool,
    pub is_popup: bool,
    pub rect: Rect,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snap {
    pub ok: bool,
    pub elements: Vec<El>,
    pub tables: Vec<Table>,
    /// With the tables: each row of the trees, such as that of the Mode pane, also when it is scrolled out of view.
    pub rows: Vec<El>,
    pub windows: Vec<Win>,
}

impl Snap {
    pub fn main(&self) -> Option<&Win> {
        self.windows.iter().find(|w| !w.is_dialog && !w.is_popup && w.title.starts_with("STM32CubeMX"))
    }
    pub fn dialogs(&self) -> Vec<&Win> {
        self.windows.iter().filter(|w| w.is_dialog).collect()
    }
}

/// The CubeMX window as Java paints it, also when other windows cover it.
pub struct Picture {
    pub ox: i32,
    pub oy: i32,
    pub w: i32,
    pub h: i32,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let (x, y) = (x - self.ox, y - self.oy);
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return [0; 3];
        }
        let i = (y * self.w + x) as usize * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Click { x: i32, y: i32, clicks: u32, right: bool },
    Drag { x: i32, y: i32, x2: i32, y2: i32 },
    /// More than zero is down.
    Scroll { x: i32, y: i32, ticks: i32 },
    /// Scroll until this cell of a table is in view.
    ShowCell { table: i32, row: i32, col: i32 },
    /// Scroll until this row of a tree is in view.
    ShowRow(Rect),
    /// Scroll until the control with just this place is in view.
    Show(Rect),
    /// Open all groups of the tree at this point.
    Unfold { x: i32, y: i32 },
    /// May CubeMX download its catalogue when the list of chips opens?
    Refresh(bool),
    Type(String),
    /// Replace the text of the focused text field in one edit.
    Paste(String),
    /// Such as `ctrl+l`.
    Keys(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Health {
    Fine,
    /// The program is there but its window does not react.
    Stuck,
    /// It crashed or was killed.
    Gone,
    /// The user closed it.
    Closed,
}

/// Everything a plan needs from CubeMX. The tests put a small CubeMX of their own behind it.
pub trait World {
    /// Seconds since some start.
    fn now(&self) -> f64;
    fn sleep(&mut self, seconds: f64);
    fn snap(&mut self, title: &str, tables: bool) -> Option<Snap>;
    /// Only the open windows, and optionally whether one named component is showing.
    fn windows(&mut self, _probe: &str) -> Option<Snap> {
        self.snap("", false)
    }
    /// The field that has the cursor.
    fn focused(&mut self) -> Option<El>;
    /// Wait until CubeMX has worked off everything that is in its queue.
    fn idle(&mut self, seconds: f64) -> bool;
    /// `Err("user")` when the user is working in the CubeMX window at this moment.
    fn act(&mut self, act: &Act) -> Result<(), String>;
    fn picture(&mut self) -> Option<Picture>;
    /// A cropped part of the window in window-relative pixels.
    fn picture_in(&mut self, _rect: Option<Rect>) -> Option<Picture> {
        self.picture()
    }
    fn health(&mut self) -> Health;
    /// Seconds since the user last clicked or typed in the CubeMX window.
    fn user_idle(&mut self) -> f64;
    /// We have started this CubeMX, and the user has never clicked or typed in it.
    fn only_ours(&mut self) -> bool;
    /// Say in the CubeMX window what the AI does (`asks`: it waits for the user). Empty takes the sign away.
    fn sign(&mut self, text: &str, asks: bool, seconds: u32);
    /// Tells one CubeMX from the next.
    fn token(&self) -> String;
    /// Seconds since its window last reacted, also before this command.
    fn silent(&mut self) -> f64 {
        0.0
    }
    /// Start CubeMX; one that hangs is ended first.
    fn restart(&mut self) -> Result<(), String>;
    /// Package, pins and interrupts of a chip, from ST's own files.
    fn chip(&self, part: &str) -> Result<Chip, String>;
    /// The names in one of ST's files that `Chip::ips` lists.
    fn names(&self, _file: &str) -> Option<Rc<Names>> {
        None
    }
    fn compile(&mut self, folder: &std::path::Path) -> Result<crate::compile::Built, String> {
        crate::compile::project(folder, 240.0)
    }
}

/// `pins` are (name, position on the package, functions), `irqs` are (name on the screen, name in the .ioc file),
/// `ips` are (peripheral, file with its names).
#[derive(Clone, Debug, Default)]
pub struct Chip {
    pub part: String,
    pub package: String,
    pub pins: Vec<(String, String, Vec<String>)>,
    pub irqs: Vec<(String, String)>,
    pub ips: Vec<(String, String)>,
    /// The DMA has a page of its own instead of a table in each peripheral.
    pub gpdma: bool,
}

pub struct Real {
    mx: Mx,
    begun: Instant,
    port: u16,
    token: String,
    line: Option<BufReader<TcpStream>>,
    version: String,
    started: bool,
    names: RefCell<BTreeMap<String, Option<Rc<Names>>>>,
}

pub fn url(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The helper as a file, one for each version.
fn helper() -> Result<PathBuf, String> {
    let hash = HELPER.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let jar = crate::setup::folder().join(format!("helper-{hash:016x}.jar"));
    if fs::metadata(&jar).is_ok_and(|m| m.len() == HELPER.len() as u64) {
        return Ok(jar);
    }
    let part = jar.with_extension(format!("{}.tmp", std::process::id()));
    let own = |at: &std::path::Path| -> std::io::Result<()> {
        #[cfg(unix)]
        fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o700))?; // the note with the token goes here
        fs::metadata(at).map(|_| ())
    };
    fs::create_dir_all(crate::setup::folder()).and_then(|_| own(&crate::setup::folder())).and_then(|_| fs::write(&part, HELPER)).and_then(|_| fs::rename(&part, &jar)).map_err(|e| format!("{}: {e}", jar.display()))?;
    Ok(jar)
}

fn note() -> PathBuf {
    crate::setup::folder().join("helper.json")
}

/// The options of a new helper. It takes a free port and a random token and writes them into the note itself: other
/// users of the computer can read the options of a program.
fn agent() -> String {
    let _ = fs::remove_file(note());
    format!("port=0,closed={},info={}", url(&closed().to_string_lossy()), url(&note().to_string_lossy()))
}

/// CubeMX writes its token here when it is closed in the normal way.
fn closed() -> PathBuf {
    crate::setup::folder().join("closed")
}

/// A program of its own that stays when this command ends, and shows no console window.
fn on_its_own(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetHandleInformation(handle: *mut std::ffi::c_void, mask: u32, flags: u32) -> i32;
        }
        // Windows gives a new program every handle that is marked for it, also when it has others for its own output.
        // Then the shell that waits for the end of our output waits until CubeMX is closed.
        for ours in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
            unsafe { SetHandleInformation(ours, 1, 0) }; // 1: HANDLE_FLAG_INHERIT; it only fails on a handle that is none
        }
        const DETACHED: u32 = 0x8 | 0x200; // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        const OUT_OF_JOB: u32 = 0x0100_0000; // some AI apps end everything that a command has started
        if let Ok(child) = cmd.creation_flags(DETACHED | OUT_OF_JOB).spawn() {
            return Ok(child);
        }
        cmd.creation_flags(DETACHED);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    cmd.spawn()
}

/// No console window for a short helper program on Windows.
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000);
    cmd.stdin(Stdio::null())
}

impl Real {
    pub fn new(mx: Mx) -> Real {
        Real { mx, begun: Instant::now(), port: 0, token: String::new(), line: None, version: String::new(), started: false, names: Default::default() }
    }

    /// Reach a CubeMX that is running; false when there is none.
    pub fn connect(&mut self) -> Result<bool, String> {
        if self.read_note() {
            // Java cannot load a second version of the helper into a running program
            return if self.version == VERSION { Ok(true) } else { Err("CubeMX still has the helper of an older stm32mx in it. Ask the user to save and close CubeMX, then run the command again.".into()) };
        }
        let jar = helper()?;
        let agent = agent();
        let out = quiet(Command::new(self.mx.java()).args(["--add-modules", "jdk.attach", "-cp"]).arg(&jar).arg("Attach").arg(&jar).arg(agent)).output();
        let out = out.map_err(|e| format!("The Java of CubeMX could not be started: {e}"))?;
        if out.status.code() == Some(3) {
            return Ok(false);
        }
        for _ in 0..100 {
            if self.read_note() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("CubeMX is open but does not let the helper in. Ask the user to save their work and close CubeMX, then run the command again: it starts CubeMX itself. {}", why.lines().next().unwrap_or("")))
    }

    fn read_note(&mut self) -> bool {
        let Some(at) = fs::read(note()).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok()) else { return false };
        self.port = at["port"].as_u64().unwrap_or(0) as u16;
        self.token = at["token"].as_str().unwrap_or("").into();
        self.started = at["started"] == true;
        self.line = None;
        self.port > 0 && self.ping().is_some()
    }

    /// Start CubeMX with the helper in it and wait for its window.
    pub fn start(&mut self) -> Result<(), String> {
        let jar = helper()?;
        let agent = format!("-javaagent:{}={}", jar.display(), agent());
        let mut child = on_its_own(Command::new(self.mx.java_window()).current_dir(&self.mx.dir).args(self.mx.flags()).arg(agent).arg("-cp").arg(&self.mx.exe).arg("com.st.microxplorer.maingui.STM32CubeMX"))
            .map_err(|e| format!("CubeMX could not be started: {e}"))?;
        let end = Instant::now() + Duration::from_secs(90);
        while Instant::now() < end {
            if let Some(code) = child.try_wait().ok().flatten() {
                return Err(format!("CubeMX closed again right after the start ({code})."));
            }
            if self.read_note() && self.snap("", false).is_some_and(|s| s.main().is_some_and(|w| w.rect.width >= 400)) {
                fs::write(note(), json!({"port": self.port, "token": self.token, "started": true}).to_string()).map_err(|e| e.to_string())?;
                self.started = true;
                let _ = self.call("/window?large=1", 5.0);
                std::thread::sleep(Duration::from_millis(500));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err("The CubeMX window did not open within 90 seconds.".into())
    }

    fn get(&mut self, path: &str, seconds: f64) -> Option<Vec<u8>> {
        for _ in 0..2 {
            // Java closes an idle connection after a while: then once more on a new one
            match self.ask(path, seconds) {
                Ok(body) => return Some(body),
                Err(_) => self.line = None,
            }
        }
        None
    }

    fn ask(&mut self, path: &str, seconds: f64) -> std::io::Result<Vec<u8>> {
        let bad = || std::io::Error::other("not an answer of the helper");
        if self.line.is_none() {
            let s = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(500))?;
            s.set_nodelay(true)?;
            self.line = Some(BufReader::new(s));
        }
        let line = self.line.as_mut().ok_or_else(bad)?;
        line.get_ref().set_read_timeout(Some(Duration::from_secs_f64(seconds)))?;
        let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Token: {}\r\n\r\n", self.token);
        line.get_mut().write_all(request.as_bytes())?; // in one piece
        let (mut head, mut size, mut ok) = (String::new(), 0usize, false);
        loop {
            head.clear();
            if line.read_line(&mut head)? == 0 {
                return Err(bad());
            }
            let l = head.trim().to_lowercase();
            if l.starts_with("http/") {
                ok = l.contains(" 200");
            } else if let Some(n) = l.strip_prefix("content-length:") {
                size = n.trim().parse().map_err(|_| bad())?;
            } else if l.is_empty() {
                break;
            }
        }
        let mut body = vec![0; size];
        line.read_exact(&mut body)?;
        if ok { Ok(body) } else { Err(bad()) }
    }

    fn ping(&mut self) -> Option<Value> {
        let v: Value = serde_json::from_slice(&self.get("/ping", 1.0)?).ok()?;
        self.version = v["version"].as_str().unwrap_or("").into();
        Some(v)
    }

    /// One action. It is sent once only: a click that arrived twice would undo itself.
    fn call(&mut self, path: &str, seconds: f64) -> Result<(), String> {
        if self.ping().is_none() {
            return Err("CubeMX does not answer.".into());
        }
        let body = self.ask(path, seconds).map_err(|e| {
            self.line = None;
            format!("CubeMX did not answer: {e}")
        })?;
        let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
        if v["ok"] == true { Ok(()) } else { Err(v["error"].as_str().unwrap_or("it did not work").into()) }
    }

    pub fn png(&mut self) -> Option<Vec<u8>> {
        self.get("/shot", 10.0)
    }
}

impl World for Real {
    fn now(&self) -> f64 {
        self.begun.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds));
    }

    fn snap(&mut self, title: &str, tables: bool) -> Option<Snap> {
        let path = format!("/snapshot?include_tables={}&interactive_only=0&max_elements=2000&max_table_rows=200&window_title={}", tables as u8, url(title));
        let mut s: Snap = serde_json::from_slice(&self.get(&path, 4.0)?).ok()?;
        if !s.ok {
            return None;
        }
        let top = s.main().map_or(0, |w| w.rect.y);
        s.elements.retain(|e| e.rect.width > 0 && e.rect.height > 0);
        s.elements.sort_by_key(|e| ((e.rect.y - top).div_euclid(10), e.rect.x));
        Some(s)
    }

    fn windows(&mut self, probe: &str) -> Option<Snap> {
        let path = if probe.is_empty() { "/snapshot?windows_only=1".into() } else { format!("/snapshot?windows_only=1&probe={}", url(probe)) };
        let s: Snap = serde_json::from_slice(&self.get(&path, 4.0)?).ok()?;
        s.ok.then_some(s)
    }

    fn focused(&mut self) -> Option<El> {
        let v: Value = serde_json::from_slice(&self.get("/focused", 2.0)?).ok()?;
        serde_json::from_value(v.get("focused")?.clone()).ok()
    }

    fn idle(&mut self, seconds: f64) -> bool {
        self.ask("/edt-idle", seconds).map_err(|_| self.line = None).is_ok()
    }

    fn act(&mut self, act: &Act) -> Result<(), String> {
        let path = match act {
            Act::Click { x, y, clicks, right } => format!("/click?x={x}&y={y}&clicks={clicks}&right={}", *right as u8),
            Act::Drag { x, y, x2, y2 } => format!("/drag?x={x}&y={y}&x2={x2}&y2={y2}"),
            Act::Scroll { x, y, ticks } => format!("/scroll?x={x}&y={y}&ticks={ticks}"),
            Act::ShowCell { table, row, col } => format!("/show?table={table}&row={row}&col={col}"),
            Act::ShowRow(r) => format!("/show?x={}&y={}&width={}&height={}&tree=1", r.x, r.y, r.width, r.height),
            Act::Show(r) => format!("/show?x={}&y={}&width={}&height={}", r.x, r.y, r.width, r.height),
            Act::Unfold { x, y } => format!("/unfold?x={x}&y={y}"),
            Act::Refresh(on) => format!("/refresh?on={}", *on as u8),
            Act::Type(text) => format!("/type?text={}", url(text)),
            Act::Paste(text) => format!("/paste?text={}", url(text)),
            Act::Keys(combo) => format!("/keys?combo={}", url(combo)),
        };
        self.call(&path, 30.0)
    }

    fn picture(&mut self) -> Option<Picture> {
        self.picture_in(None)
    }

    fn picture_in(&mut self, rect: Option<Rect>) -> Option<Picture> {
        let (path, ox, oy) = match rect {
            Some(r) if r.width > 0 && r.height > 0 && r.x >= 0 && r.y >= 0 => (format!("/shot?raw=1&x={}&y={}&w={}&h={}", r.x, r.y, r.width, r.height), r.x, r.y),
            _ => ("/shot?raw=1".into(), 0, 0),
        };
        let raw = self.get(&path, 10.0)?;
        let num = |at: usize| raw.get(at..at + 4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let (w, h) = (num(0)?, num(4)?);
        (raw.len() == 8 + (w * h * 3) as usize).then(|| Picture { ox, oy, w, h, rgb: raw[8..].to_vec() })
    }

    fn health(&mut self) -> Health {
        if self.ping().is_none() {
            // Windows needs 2 s to say that nobody listens; a busy CubeMX still takes the call
            if TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_secs(4)).is_ok() {
                return Health::Stuck;
            }
            if fs::read_to_string(closed()).is_ok_and(|t| t == self.token) { Health::Closed } else { Health::Gone }
        } else if self.idle(3.0) {
            Health::Fine
        } else {
            Health::Stuck
        }
    }

    fn user_idle(&mut self) -> f64 {
        self.ping().and_then(|v| v["user_ms"].as_f64()).map_or(1e9, |ms| ms / 1000.0)
    }

    fn silent(&mut self) -> f64 {
        self.ping().and_then(|v| v["silent_ms"].as_f64()).map_or(0.0, |ms| ms / 1000.0)
    }

    fn only_ours(&mut self) -> bool {
        self.started && self.ping().is_some_and(|v| v["touched"] == false)
    }

    fn sign(&mut self, text: &str, asks: bool, seconds: u32) {
        let _ = self.get(&format!("/sign?text={}&asks={}&seconds={seconds}", url(text), asks as u8), 1.0);
    }

    fn token(&self) -> String {
        self.token.clone()
    }

    fn chip(&self, part: &str) -> Result<Chip, String> {
        let db = self.mx.dir.join("db").join("mcu");
        let read = |name: &str| fs::read(db.join(name)).map(|raw| String::from_utf8_lossy(&raw).into_owned()).map_err(|e| format!("{}: {e}", db.join(name).display()));
        let families = read("families.xml")?;
        let of = |tag: &str, key: &str| Some(tag.split_once(&format!(" {key}=\""))?.1.split('"').next()?.to_string());
        let known = |name: &str| families.contains(&format!("RefName=\"{name}\""));
        // ST's names have an x for what may differ, part numbers have none
        let named = |tag: &&str| tag.starts_with("Mcu ") && of(tag, "RefName").is_some_and(|n| n == part || !part.contains('x') && crate::runner::is_chip(&n, part, known));
        let file = families.split('<').find(named).and_then(|t| of(t, "Name")).ok_or(format!("Chip '{part}' is not in the CubeMX database."))?;
        let chip = read(&format!("{file}.xml"))?;
        let tags = || chip.split('<');
        let package = tags().find(|t| t.starts_with("Mcu ")).and_then(|t| of(t, "Package")).unwrap_or_default();
        let mut pins: Vec<(String, String, Vec<String>)> = vec![];
        for tag in tags() {
            match (tag.split(' ').next(), of(tag, "Name"), pins.last_mut()) {
                (Some("Pin"), Some(name), _) => pins.push((name, of(tag, "Position").unwrap_or_default(), vec!["Reset_State".into()])),
                (Some("Signal"), Some(name), Some((pin, _, functions))) if name == "GPIO" => {
                    let line: String = pin.chars().skip(2).take_while(char::is_ascii_digit).collect();
                    functions.extend(of(tag, "IOModes").unwrap_or_default().split(',').map(|m| match m {
                        "EVENTOUT" => m.into(),
                        "EXTI" => format!("GPIO_EXTI{line}"),
                        _ => m.strip_prefix("LP").map_or_else(|| format!("GPIO_{m}"), |m| format!("LPGPIO_{m}")),
                    }));
                }
                (Some("Signal"), Some(name), Some((_, _, functions))) => functions.push(name),
                _ => {}
            }
        }
        let gpdma = tags().any(|t| t.starts_with("IP ") && of(t, "InstanceName").as_deref() == Some("GPDMA1"));
        let ips = tags().filter(|t| t.starts_with("IP ")).filter_map(|t| Some((of(t, "InstanceName")?, format!("IP/{}-{}_Modes.xml", of(t, "Name")?, of(t, "Version")?)))).collect();
        let mut irqs = vec![];
        for ip in tags().filter(|t| t.starts_with("IP ")) {
            let (Some(name), Some(version)) = (of(ip, "Name").filter(|n| n.starts_with("NVIC")), of(ip, "Version")) else { continue };
            let table = read(&format!("IP/{name}-{version}_Modes.xml"))?;
            irqs.extend(table.split('<').filter_map(|t| Some((of(t, "Comment")?, of(t, "Value")?.split_once("_IRQn")?.0.to_string() + "_IRQn"))));
        }
        Ok(Chip { part: part.into(), package, pins, irqs, ips, gpdma })
    }

    fn names(&self, file: &str) -> Option<Rc<Names>> {
        let read = || Some(Rc::new(Names::parse(&String::from_utf8_lossy(&fs::read(self.mx.dir.join("db").join("mcu").join(file)).ok()?))));
        self.names.borrow_mut().entry(file.into()).or_insert_with(read).clone()
    }

    fn restart(&mut self) -> Result<(), String> {
        let _ = self.ask("/exit", 2.0);
        self.line = None;
        for _ in 0..50 {
            if self.ping().is_none() {
                break;
            }
            self.sleep(0.1);
        }
        self.start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{Ioc, not_in_file, parse_plan};
    use std::net::TcpListener;

    #[test]
    fn the_program_and_the_helper_have_the_same_version() {
        assert!(include_str!("java/MxHelper.java").contains(&format!("\\\"version\\\":\\\"{VERSION}\\\"")));
    }

    #[test]
    fn an_answer_of_the_helper_is_read_and_sorted() {
        let raw = r#"{"ok":true,"elements":[{"role":"label","name":"b","rect":{"x":50,"y":21,"width":5,"height":5},"rect_derived":false},
            {"role":"label","name":"a","rect":{"x":10,"y":25,"width":5,"height":5}},{"role":"label","name":"gone","rect":{"x":1,"y":1,"width":0,"height":5}}],
            "windows":[{"title":"Q","is_dialog":true,"rect":{}}]}"#;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut real = Real::new(Mx::default());
        (real.port, real.token) = (listener.local_addr().unwrap().port(), "t".into());
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0; 2048];
            let n = s.read(&mut buf).unwrap();
            write!(s, "HTTP/1.1 200 OK\r\nContent-length: {}\r\n\r\n{raw}", raw.len()).unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        let s = real.snap("New Project from a MCU/MPU", false).unwrap();
        assert_eq!(s.elements.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(s.dialogs().len() == 1 && s.main().is_none());
        let asked = server.join().unwrap();
        assert!(asked.contains("X-Token: t") && asked.contains("window_title=New%20Project%20from%20a%20MCU%2FMPU "));
    }

    /// Every interrupt that ST names for a chip must be found in a file that has only this one, and in no other.
    #[test]
    fn the_interrupts_of_a_chip_are_known_by_both_names() {
        let Ok(mx) = Mx::find() else { return }; // needs the files of a CubeMX
        let real = Real::new(mx);
        for part in ["STM32F429ZITx", "STM32U575ZITxQ", "STM32H745ZITx", "STM32G071RBTx", "STM32WB55RGVx"] {
            let irqs = real.chip(part).unwrap().irqs;
            assert!(irqs.len() > 20, "{part}: {}", irqs.len());
            for (shown, key) in &irqs {
                let step = &parse_plan(&format!("irq {shown}")).unwrap()[0];
                let only = |key: &str| not_in_file(&Ioc::parse(&format!("NVIC.{key}=true\\:5\\:0")), step, &irqs);
                assert_eq!(only(key), "", "{part}: {shown} {key}");
                assert_ne!(only("None_IRQn"), "", "{part}: {shown}");
            }
        }
    }

    #[test]
    fn the_pins_of_a_chip_are_read_with_their_functions() {
        let Ok(mx) = Mx::find() else { return }; // needs the files of a CubeMX
        let real = Real::new(mx);
        let chip = |part: &str| real.chip(part).unwrap();
        let can = |part: &str, pin: &str| chip(part).pins.into_iter().find(|(n, ..)| n == pin).map(|(.., f)| f).unwrap_or_default();
        let (q, f4) = (can("STM32U575ZIT6Q", "PB10"), can("STM32F429ZITx", "PB7"));
        assert!(["Reset_State", "GPIO_Output", "GPIO_EXTI10", "EVENTOUT", "LPGPIO_Input", "TIM2_CH3"].iter().all(|f| q.iter().any(|x| x == f)), "{q:?}");
        assert!(f4.iter().any(|f| f == "I2C1_SDA") && !f4.iter().any(|f| f.starts_with("LPGPIO")), "{f4:?}");
        assert!(can("STM32U575ZIT6Q", "PB12").is_empty() && !can("STM32U575ZIT6", "PB12").is_empty()); // two chips
        assert!(chip("STM32U575ZIT6Q").gpdma && chip("STM32H563ZITx").gpdma && !chip("STM32F429ZIT6").gpdma);
        assert!(real.chip("STM32F429").is_err());
    }

    /// An AI app reads our answer through a pipe. It must close when we end, although CubeMX stays.
    #[test]
    #[allow(clippy::zombie_processes)]
    fn a_program_that_stays_does_not_hold_our_output() {
        if std::env::var_os("STM32MX_TEST_STAY").is_some() {
            let stay = if cfg!(windows) { ["ping", "-n", "9", "127.0.0.1"].to_vec() } else { ["sleep", "8"].to_vec() };
            on_its_own(Command::new(stay[0]).args(&stay[1..])).unwrap();
            return;
        }
        let begun = Instant::now();
        let me = ["--exact", "mx::tests::a_program_that_stays_does_not_hold_our_output"];
        let out = Command::new(std::env::current_exe().unwrap()).args(me).env("STM32MX_TEST_STAY", "1").output().unwrap();
        assert!(out.status.success() && begun.elapsed().as_secs() < 5, "{:?} {out:?}", begun.elapsed());
    }
}
