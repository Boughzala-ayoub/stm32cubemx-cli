//! A small CubeMX to try the runner on: some pages, lists, a table, a clock tree and dialogs, with a clock of its
//! own. It can lose clicks, crash, hang, lose track, or have a user in it.

use super::*;
use crate::{mx::Table, session::tests::own_folder};
use std::collections::{BTreeMap, VecDeque};

type Dialog = (&'static str, &'static str, &'static [&'static str]);

#[derive(PartialEq)]
enum Kind {
    List(&'static [&'static str]),
    Tick,
    Param,
}
use Kind::*;

/// Page, setting, kind, value of a new project, and what must be set before.
type Setting = (&'static str, &'static str, Kind, &'static str, Option<(&'static str, &'static str)>);
const SETTINGS: &[Setting] = &[
    ("SPI1", "Mode", List(&["Disable", "Full-Duplex Master", "Transmit Only Master"]), "Disable", None),
    ("SPI1", "Data Size", Param, "8", None),
    ("ADC1", "IN0", Tick, "false", None),
    ("ADC1", "Continuous Requests", Param, "Disabled", Some(("SPI1", "Mode"))),
    ("ADC1", "A > Ratio", Param, "1", None),
    ("ADC1", "B > Ratio", Param, "1", None),
    ("PWR", "Power Regulator", List(&["LDO", "SMPS"]), "LDO", None),
    ("RCC", "Low Speed Clock (LSE)", List(&["Disable", "BYPASS Clock Source", "Crystal/Ceramic Resonator"]), "Crystal/Ceramic Resonator", None),
];
const PAGES: [&str; 6] = ["ADC1", "GPIO", "PWR", "RCC", "SPI1", "SYS"];

#[derive(Default)]
struct Fake {
    t: f64,
    starts: u32,
    title: String,
    file: String,
    disk: BTreeMap<String, BTreeMap<String, String>>,
    set: BTreeMap<String, String>,
    tab: String,
    page: String,
    search: String,
    divider: i32,
    list: String,
    focus: String,
    typed: String,
    fresh: bool,
    dialogs: VecDeque<Dialog>,
    pressed: Vec<String>,
    after_generate: Vec<Dialog>,
    acts: usize,
    lose: Vec<&'static str>,
    crash_at: Vec<usize>,
    health: Option<Health>,
    closed_by_user: bool,
    user_until: f64,
    lost_track: bool,
    signs: Vec<(String, bool)>,
}

fn el(role: &str, name: &str, value: &str, [x, y, w, h]: [i32; 4]) -> El {
    El { role: role.into(), name: name.into(), value: value.into(), states: vec!["enabled".into()], rect: Rect { x, y, width: w, height: h }, row: -1, col: -1, ..Default::default() }
}

fn inside(e: &El, x: i32, y: i32) -> bool {
    let r = e.rect;
    (r.x..r.right()).contains(&x) && (r.y..r.bottom()).contains(&y)
}

impl Fake {
    fn new() -> Fake {
        Fake { title: "STM32CubeMX Untitled".into(), tab: "Pinout & Configuration".into(), page: "SYS".into(), divider: 500, starts: 1, ..Default::default() }
    }

    fn get(&self, page: &str, key: &str) -> String {
        let new = SETTINGS.iter().find(|s| s.0 == page && s.1 == key).map_or("", |s| s.3);
        self.set.get(&format!("{page}.{key}")).cloned().unwrap_or(new.into())
    }

    fn put(&mut self, page: &str, key: &str, val: &str) {
        let need = SETTINGS.iter().find(|s| s.0 == page && s.1 == key).and_then(|s| s.4);
        if need.is_none_or(|(p, k)| self.get(p, k) != "Disable") {
            self.set.insert(format!("{page}.{key}"), val.into());
            self.title = self.title.replace(".ioc:", ".ioc*:");
        }
    }

    fn dialog(&self) -> Option<&Dialog> {
        self.dialogs.front()
    }

    fn mode_rows(&self) -> Vec<(&'static str, &'static Kind, i32)> {
        let rows = SETTINGS.iter().filter(|s| s.0 == self.page && s.2 != Param).enumerate();
        rows.map(|(i, s)| (s.1, &s.2, 240 + 30 * i as i32)).filter(|(.., y)| *y + 20 < self.divider).collect()
    }

    /// Rows of the table: the name, and the key of a value or nothing for the head of a section.
    fn params(&self) -> Vec<(&'static str, Option<&'static str>)> {
        let mut out = vec![];
        for s in SETTINGS.iter().filter(|s| s.0 == self.page && s.2 == Param) {
            if let Some((section, name)) = s.1.split_once(" > ") {
                out.extend([(section, None), (name, Some(s.1))]);
            } else {
                out.push((s.1, Some(s.1)));
            }
        }
        out
    }

    fn elements(&self) -> Vec<El> {
        let mut out = vec![];
        if let Some((title, text, buttons)) = self.dialog() {
            out.push(el("label", text, "", [700, 400, 300, 20]));
            out.extend(buttons.iter().enumerate().map(|(i, b)| el("push button", b, "", [700 + 100 * i as i32, 600, 90, 20])));
            if ["Open", "Save Project As", "New Project"].contains(title) {
                out.push(el("text", if *title == "New Project" { "PN_search" } else { "" }, &self.typed, [700, 500, 300, 20]));
            }
            if *title == "New Project" && self.typed.starts_with("STM32") {
                out.push(El { col_header: "Commercial Part No".into(), ..el("table cell", &self.typed, "", [700, 540, 200, 20]) });
            }
            return out;
        }
        for (i, name) in ["Pinout & Configuration", "Clock Configuration", "Project Manager"].iter().enumerate() {
            let mut tab = el("page tab", name, "", [400 * i as i32, 100, 390, 30]);
            tab.states.extend((self.tab == *name).then(|| "selected".into()));
            out.push(tab);
        }
        out.push(el("push button", "GENERATE CODE", "", [1700, 60, 100, 20]));
        if self.tab == "Clock Configuration" {
            let clock = |k: &str, new: &str| self.set.get(k).cloned().unwrap_or(new.into());
            for (osc, y) in [("HSE", 350), ("LSE", 250)] {
                out.extend([el("text", "", osc, [300, y, 40, 20]), el("text", osc, &clock(osc, if osc == "HSE" { "8" } else { "32.768" }), [200, y, 60, 20])]);
            }
            out.push(el("label", "System Clock Mux", "", [600, 300, 100, 16]));
            for (i, src) in ["HSI", "PLLCLK"].iter().enumerate() {
                let y = 320 + 45 * i as i32;
                let on = clock("mux", "HSI") == *src;
                out.extend([el("label", src, "", [600, y, 40, 16]), El { checked_state: on.to_string(), ..el("radio button", "", "", [650, y + 5, 16, 16]) }]);
            }
            for (i, (name, role, value)) in [("SYSCLK (MHz)", "text", clock("hz", "16")), ("AHB Prescaler", "combo box", "/ 1".into()), ("HCLK (MHz)", "text", clock("hz", "16"))].into_iter().enumerate() {
                let x = 800 + 100 * i as i32;
                out.extend([el("label", name, "", [x, 300, 90, 16]), el(role, name, if self.focus == name { &self.typed } else { &value }, [x, 320, 60, 16])]);
            }
            return out;
        }
        if self.tab != "Pinout & Configuration" {
            return out;
        }
        // the box is 360 wide, but the pane beside it covers all of it that is right of 194
        let items = if self.search.is_empty() { PAGES.map(String::from).to_vec() } else { vec![] };
        out.push(El { items, ..el("combo box", "FindPeripheralComboBox", &self.search, [34, 180, 360, 20]) });
        let hits = PAGES.iter().filter(|p| self.focus == "search" && !self.search.is_empty() && p.starts_with(&self.search));
        out.extend(hits.enumerate().map(|(i, p)| El { row: i as i32, ..el("list item", p, "", [34, 200 + 20 * i as i32, 150, 20]) }));
        out.push(el("label", &format!("{} Mode and Configuration", self.page), "", [400, 180, 640, 20]));
        out.push(el("label", "Mode", "", [400, 200, 640, 20]));
        out.push(el("label", "Configuration", "", [400, self.divider, 640, 20]));
        for (key, kind, y) in self.mode_rows() {
            let val = self.get(&self.page, key);
            out.push(match kind {
                List(items) => El { row_label: key.into(), items: items.iter().map(|i| i.to_string()).collect(), ..el("combo box", key, &val, [500, y, 300, 20]) },
                _ => El { checked_state: val, ..el("check box", key, "", [500, y, 300, 20]) },
            });
            if let (List(items), true) = (kind, self.list == key) {
                out.extend(items.iter().enumerate().map(|(i, n)| El { row: i as i32, ..el("list item", n, "", [1100, 300 + 20 * i as i32, 200, 20]) }));
            }
        }
        for (i, (name, key)) in self.params().into_iter().enumerate() {
            let y = self.divider + 60 + 20 * i as i32;
            out.push(El { row_label: name.into(), col: 0, ..el("table cell", name, "", [400, y, 300, 20]) });
            out.push(El { row_label: name.into(), col: 1, ..el("table cell", "", &key.map_or(String::new(), |k| self.get(&self.page, k)), [700, y, 300, 20]) });
        }
        out
    }

    fn load(&mut self, path: &str) {
        self.set = self.disk.get(path).cloned().unwrap_or_default();
        (self.file, self.lost_track) = (path.into(), false);
        self.title = format!("STM32CubeMX {}: STM32F429ZITx", Path::new(path).file_name().unwrap().to_string_lossy());
    }

    fn save(&mut self) {
        let path = self.file.clone();
        let own: String = self.set.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, format!("Mcu.Family=STM32F4\nMcu.CPN=STM32F429ZIT6\nMxCube.Version=6.18.0\nPA13.Signal=SWDIO\n{own}")).unwrap();
        self.disk.insert(path.clone(), self.set.clone());
        self.title = format!("STM32CubeMX {}: STM32F429ZITx", Path::new(&path).file_name().unwrap().to_string_lossy());
    }

    fn press(&mut self, button: &str) {
        let (title, ..) = self.dialogs.pop_front().unwrap();
        self.pressed.push(format!("{title}: {button}"));
        if title == "New Project" {
            *self = Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), set: BTreeMap::new(), file: String::new(), page: "SYS".into(), lost_track: false, ..std::mem::take(self) };
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        let all: Vec<El> = self.elements().into_iter().filter(|e| inside(e, x, y)).collect();
        let (list, was) = (std::mem::take(&mut self.list), std::mem::take(&mut self.focus));
        let Some(e) = all.iter().find(|e| e.role == "list item").or(all.last()).cloned() else { return };
        let what = if e.name.is_empty() { e.row_label.clone() } else { e.name.clone() };
        if let Some(i) = self.lose.iter().position(|l| *l == what) {
            self.lose.remove(i);
            return;
        }
        match e.role.as_str() {
            "push button" if self.dialog().is_some() => self.press(&e.name),
            "push button" => self.dialogs.extend(self.after_generate.drain(..)),
            "page tab" => self.tab = e.name,
            "text" => (self.focus, self.fresh) = (if e.name.is_empty() { "field".into() } else { e.name }, false),
            "combo box" if e.name == "FindPeripheralComboBox" => self.focus = if x < 194 { "search".into() } else { String::new() },
            "combo box" => self.list = e.name,
            "radio button" => {
                let src = if e.rect.y < 350 { "HSI" } else { "PLLCLK" };
                self.set.insert("mux".into(), src.into());
            }
            "check box" => {
                let on = self.get(&self.page, &e.name) != "true";
                self.put(&self.page.clone(), &e.name, &on.to_string());
            }
            "list item" if !list.is_empty() => self.put(&self.page.clone(), &list, &e.name),
            "list item" if was == "search" => {
                if !self.lost_track {
                    self.page = e.name;
                }
                self.search = String::new();
            }
            "table cell" if e.col == 1 => {
                let row = (e.rect.y - self.divider - 60) / 20;
                self.focus = self.params()[row as usize].1.unwrap_or("").into();
                self.typed = self.get(&self.page, &self.focus);
            }
            _ => {}
        }
    }

    fn enter(&mut self) {
        let typed = self.typed.clone();
        match self.dialog().map(|d| d.0) {
            Some("Open") => {
                self.dialogs.pop_front();
                self.load(&typed);
            }
            Some("Save Project As") => {
                self.dialogs.pop_front();
                self.file = format!("{typed}/{}.ioc", Path::new(&typed).file_name().unwrap().to_string_lossy());
                self.save();
            }
            Some(_) => {}
            None if self.focus == "HCLK (MHz)" => {
                if self.set.get("mux").is_some_and(|m| m == "PLLCLK") || typed == "16" {
                    self.set.insert("hz".into(), typed);
                } else {
                    self.dialogs.push_back(("Clock Wizard", "No solution found using the current selected sources", &["Ok", "Cancel"]));
                }
                self.focus = String::new();
            }
            None if ["HSE", "LSE"].contains(&self.focus.as_str()) => {
                if self.focus == "HSE" || self.get("RCC", "Low Speed Clock (LSE)").starts_with("BYPASS") {
                    self.set.insert(self.focus.clone(), typed);
                }
            }
            None if !self.focus.is_empty() && self.focus != "search" => self.put(&self.page.clone(), &self.focus.clone(), &typed),
            None => {}
        }
    }
}

impl World for Fake {
    fn now(&self) -> f64 {
        self.t
    }
    fn sleep(&mut self, seconds: f64) {
        self.t += seconds;
    }
    fn snap(&mut self, _title: &str, tables: bool) -> Option<Snap> {
        self.t += 0.01;
        if self.health.is_some() {
            return None;
        }
        let win = |title: &str, is_dialog| Win { title: title.into(), is_dialog, is_popup: false, rect: Rect { x: 0, y: 0, width: 1920, height: 1080 } };
        let mut s = Snap { ok: true, elements: self.elements(), windows: vec![win(&self.title, false)], ..Default::default() };
        s.windows.extend(self.dialog().map(|d| win(d.0, true)));
        if tables && self.dialog().is_none() && self.tab.starts_with("Pinout") {
            let cells = |(i, (name, key)): (usize, (&str, Option<&str>))| {
                let y = self.divider + 70 + 20 * i as i32;
                let val = key.map_or(String::new(), |k| self.get(&self.page, k));
                vec![Cell { name: name.into(), text: name.into(), screen_y: y, ..Default::default() }, Cell { text: val.clone(), value: val, editable: key.is_some(), screen_y: y, ..Default::default() }]
            };
            s.tables = vec![Table { table_rect: Rect { x: 400, y: self.divider + 60, width: 600, height: 400 }, rows: self.params().into_iter().enumerate().map(cells).collect(), ..Default::default() }];
        }
        Some(s)
    }
    fn focused(&mut self) -> Option<El> {
        let row = self.params().iter().position(|(_, k)| *k == Some(self.focus.as_str()))? as i32;
        Some(el("text", "", &self.typed, [700, self.divider + 60 + 20 * row, 300, 20]))
    }
    fn idle(&mut self, seconds: f64) -> bool {
        self.t += if self.health.is_some() { seconds } else { 0.001 };
        self.health.is_none()
    }
    fn act(&mut self, act: &Act) -> Result<(), String> {
        self.t += 0.01;
        if self.user_idle() < 2.0 {
            return Err("user".into());
        }
        self.acts += 1;
        if self.crash_at.first() == Some(&self.acts) {
            self.crash_at.remove(0);
            self.health = Some(if self.closed_by_user { Health::Closed } else { Health::Gone });
        }
        if self.health.is_some() {
            return Err("CubeMX does not answer.".into());
        }
        match act {
            Act::Click { x, y, .. } => self.click(*x, *y),
            Act::Drag { y2, .. } => self.divider = *y2,
            Act::Scroll { .. } => {}
            Act::Type(text) => {
                let field = if self.focus == "search" { &mut self.search } else { &mut self.typed };
                if std::mem::take(&mut self.fresh) {
                    field.clear();
                }
                field.push_str(text);
            }
            Act::Keys(k) => match k.as_str() {
                "ctrl+a" => self.fresh = true,
                "enter" => self.enter(),
                "esc" => self.list = String::new(),
                "ctrl+s" if self.file.is_empty() => (self.typed, _) = (String::new(), self.dialogs.push_back(("Save Project As", "Folder", &["Save"]))),
                "ctrl+s" => self.save(),
                "ctrl+n" => (self.typed, _) = (String::new(), self.dialogs.push_back(("New Project", "", &["Start Project"]))),
                "ctrl+l" => (self.typed, _) = (String::new(), self.dialogs.push_back(("Open", "File", &["Open"]))),
                _ => {}
            },
        }
        Ok(())
    }
    fn picture(&mut self) -> Option<Picture> {
        Some(Picture { w: 1920, h: 1080, rgb: vec![255; 1920 * 1080 * 3] })
    }
    fn health(&mut self) -> Health {
        self.t += 0.1;
        self.health.unwrap_or(Health::Fine)
    }
    fn user_idle(&mut self) -> f64 {
        if self.t < self.user_until { 0.0 } else { 1e9 }
    }
    fn sign(&mut self, text: &str, asks: bool, _: u32) {
        self.signs.push((text.into(), asks));
    }
    fn token(&self) -> String {
        self.starts.to_string()
    }
    fn restart(&mut self) -> Result<(), String> {
        let old = std::mem::take(self);
        *self = Fake { starts: old.starts + 1, t: old.t, acts: old.acts, crash_at: old.crash_at, disk: old.disk, signs: old.signs, ..Fake::new() };
        Ok(())
    }
    fn chip(&self, _: &str) -> Result<Chip, String> {
        Err("no chip".into())
    }
    fn compile(&mut self, _: &Path) -> Result<Built, String> {
        Ok(Built { ok: true, ..Default::default() })
    }
}

/// Send a plan and give back the answer, with the session kept like between two commands.
fn send(w: &mut Fake, s: &mut Session, plan: &str) -> Value {
    let mut r = Runner::new(w, std::mem::take(s));
    let done = r.run(plan, 600.0);
    let out = r.answer(done, 1.0);
    *s = r.s;
    out
}

fn steps(v: &Value) -> Vec<&str> {
    v["steps"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

fn failed_at_first() -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    learn::runs().last().and_then(|r| r["failed"].as_array().cloned()).unwrap_or_default().iter().map(|f| (text(&f["step"]), text(&f["solved"]))).collect()
}

const PLAN: &str = "new STM32F429ZIT6\nSPI1: Mode=Transmit Only Master; Data Size=16\nADC1: IN0=on";

#[test]
fn a_plan_is_done_and_sending_it_again_changes_nothing() {
    let own = own_folder();
    let plan = format!("{PLAN}\nsave {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, &plan);
    assert_eq!(v["status"], "applied", "{v:#}");
    assert_eq!((w.get("SPI1", "Mode"), w.get("SPI1", "Data Size"), w.get("ADC1", "IN0")), ("Transmit Only Master".into(), "16".into(), "true".into()));
    assert!(failed_at_first().is_empty() && w.signs.iter().any(|(t, _)| t.contains("SPI1: Data Size=16")) && w.signs.last().unwrap().0.is_empty());
    let v = send(&mut w, &mut s, &plan);
    assert_eq!(steps(&v).iter().filter(|s| s.starts_with("already_set")).count(), 4, "{v:#}");
}

#[test]
fn a_lost_click_is_made_again_at_once() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.lose = vec!["IN0", "Mode", "Mode", "Mode"]; // a list gets two clicks in one try
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}", own.0.join("a/a.ioc").display()));
    assert_eq!(v["status"], "applied", "{v:#}");
    assert!(steps(&v).contains(&"applied: ADC1: IN0=on (second try)") && steps(&v).contains(&"applied: SPI1: Mode=Transmit Only Master (second try)"));
    assert!(failed_at_first().iter().all(|(_, how)| how == "tried again at once") && learn::rules().len() == learn_shipped());
}

fn learn_shipped() -> usize {
    serde_json::from_str::<Vec<Value>>(include_str!("../rules.json")).unwrap().len()
}

#[test]
fn what_came_too_early_works_at_the_end_and_is_right_the_next_time() {
    let own = own_folder();
    let plan = |n: &str| format!("new STM32F429ZIT6\nADC1: Continuous Requests=Enabled\nSPI1: Mode=Transmit Only Master\nsave {}", own.0.join(format!("{n}/{n}.ioc")).display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, &plan("a"));
    assert!(v["status"] == "applied" && steps(&v).iter().any(|s| s.contains("Continuous Requests=Enabled (worked at the end)")), "{v:#}");
    assert!(v["learned"].to_string().contains("after the rest of the plan"));
    let v = send(&mut w, &mut s, &plan("b"));
    assert!(v["status"] == "applied" && failed_at_first().is_empty(), "{v:#}");
}

#[test]
fn an_unclear_name_is_for_the_ai_to_correct_and_is_learned() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let v = send(&mut w, &mut s, &format!("{PLAN}\nADC1: Ratio=3\n{save}"));
    assert!(v["status"] == "not_applied" && v["not_done"].as_array().unwrap().len() == 1 && v["not_done"].to_string().contains("fits several rows"), "{v:#}");
    let v = send(&mut w, &mut s, &format!("ADC1: B > Ratio=3\n{save}"));
    assert!(v["status"] == "applied" && w.get("ADC1", "B > Ratio") == "3" && w.get("ADC1", "A > Ratio") == "1", "{v:#}");
    assert!(learn::rules().iter().any(|r| r.as_key.as_deref() == Some("B > Ratio")));
}

#[test]
fn when_cubemx_loses_track_the_saved_project_is_opened_again() {
    let own = own_folder();
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    (w.lost_track, w.page) = (true, "SYS".into());
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=8\n{save}"));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "8", "{v:#}");
    assert!(steps(&v).contains(&"applied: open the saved project again") && s.reopened);
    assert_eq!(failed_at_first(), [("SPI1: Data Size=8".into(), "worked after the project was opened again".into())]);
}

#[test]
fn the_user_goes_first_in_the_window() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    w.user_until = 5.0;
    let v = send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    assert!(v["status"] == "applied" && failed_at_first().is_empty() && w.signs.iter().any(|(t, asks)| *asks && t.contains("Your turn")), "{v:#}");
    w.user_until = 1e6;
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=8\n{save}"));
    assert!(v["next"].as_str().unwrap().contains("The user is working") && s.rest.is_some(), "{v:#}");
    w.user_until = 0.0;
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "8", "{v:#}");
}

#[test]
fn a_crash_at_any_moment_costs_no_work() {
    let own = own_folder();
    let run = |at: usize| {
        let file = own.0.join(format!("c{at}/c{at}.ioc"));
        let (mut w, mut s) = (Fake::new(), Session::default());
        w.crash_at = vec![at];
        let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}", file.display()));
        let ioc = std::fs::read_to_string(file).unwrap();
        assert!(v["status"] == "applied" && ioc.contains("SPI1.Data Size=16") && ioc.contains("SPI1.Mode=Transmit Only Master") && ioc.contains("ADC1.IN0=true"), "crash at {at}: {v:#}");
        (w.acts, w.starts)
    };
    let (all, starts) = run(0); // no crash
    assert!(all > 25 && starts == 1);
    for at in 1..=all {
        assert_eq!(run(at).1, 2, "crash at {at}");
    }
}

#[test]
fn a_crash_after_the_save_opens_the_file_and_does_the_new_lines_again() {
    let own = own_folder();
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    w.crash_at = vec![w.acts + 6];
    let v = send(&mut w, &mut s, &format!("PWR: Power Regulator=SMPS\nSPI1: Data Size=8\n{save}"));
    assert!(v["status"] == "applied" && steps(&v).iter().any(|s| s.starts_with("applied: open ")), "{v:#}");
    assert_eq!([w.get("PWR", "Power Regulator"), w.get("SPI1", "Data Size"), w.get("ADC1", "IN0")], ["SMPS", "8", "true"]);
}

#[test]
fn it_stops_when_the_user_closed_cubemx_or_when_it_crashes_again_and_again() {
    let own = own_folder();
    let plan = format!("{PLAN}\nsave {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    (w.crash_at, w.closed_by_user) = (vec![12], true);
    let v = send(&mut w, &mut s, &plan);
    assert!(v["error"].as_str().unwrap().contains("The user closed CubeMX") && w.starts == 1, "{v:#}");
    w.restart().unwrap(); // the next command starts it
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.get("ADC1", "IN0") == "true", "{v:#}");

    let (mut w, mut s) = (Fake::new(), Session::default());
    w.crash_at = vec![5, 10, 15, 20, 25];
    let v = send(&mut w, &mut s, &plan);
    assert!(v["error"].as_str().unwrap().contains("stopped 3 times") && w.starts == 3, "{v:#}");
}

#[test]
fn a_cubemx_that_hangs_with_the_users_project_is_not_ended_without_asking() {
    let own = own_folder();
    let file = own.0.join("mine.ioc");
    std::fs::write(&file, "Mcu.Family=STM32F4\n").unwrap();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, &format!("open {}", file.display()));
    assert!(v["status"] == "applied" && std::fs::read_dir(&own.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("mine.ioc.stm32mx_backup_")), "{v:#}");
    w.health = Some(Health::Stuck);
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "needs_user_decision" && w.starts == 1, "{v:#}");
    let ask = s.pending.clone().unwrap();
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(r.answered(&ask, "end it and start again", "relayed", "yes").is_ok());
    let mut s = r.s;
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "8" && w.file.ends_with("mine.ioc"), "{v:#}");
}

const DONE_MESSAGE: Dialog = ("Code Generation", "The Code is successfully generated under C:/x", &["Open Folder", "Open Project", "Close"]);
const SMPS: Dialog = ("Warning: Power", "On this product SMPS must be enabled. Do you want to continue?", &["Yes", "No"]);

#[test]
fn no_code_is_made_from_wrong_values() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![("Warning", "These peripherals still have some not configured or wrong parameter values:<br>[Clock, RCC] Do you still want to generate code ?", &["Yes", "No"])];
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}\nbuild", own.0.join("a/a.ioc").display()));
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("Clock, RCC") && v["not_done"].to_string().contains("Not compiled"), "{v:#}");
    assert!(w.pressed.contains(&"Warning: No".into()));
}

#[test]
fn a_dialog_goes_to_the_user_and_practice_solves_the_supply_warning() {
    let own = own_folder();
    let file = |dir: &str| own.0.join(dir).join("a/a.ioc").display().to_string();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![SMPS];
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}\nbuild", file("work")));
    assert!(v["status"] == "needs_user_decision" && v["choices"] == json!(["Yes", "No"]) && w.signs.last().unwrap().1, "{v:#}");
    let ask = s.pending.clone().unwrap();
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(r.answered(&ask, "Yes", "relayed", "go on").is_ok());
    let mut s = r.s;
    w.after_generate = vec![SMPS, DONE_MESSAGE]; // the step is done again, and the same warning comes again
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && v["build"]["ok"] == true && w.pressed.iter().filter(|p| p.ends_with(": Yes")).count() == 2, "{v:#}");
    assert!(std::fs::read_to_string(own.0.join("work/a/.stm32cubemx_decisions.json")).unwrap().contains("\"relayed\""));

    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![SMPS];
    let v = send(&mut w, &mut s, &format!("practice on\n{PLAN}\nsave {}\ngenerate", file("practice")));
    // SMPS was chosen by the AI and the code asked for again; this small CubeMX then gives no second answer
    assert!(w.get("PWR", "Power Regulator") == "SMPS" && w.pressed.contains(&"Warning: Power: No".into()) && v["not_done"].to_string().contains("was not generated"), "{v:#}");
    let log = std::fs::read_to_string(own.0.join("practice/a/.stm32cubemx_decisions.json")).unwrap();
    assert!(log.contains("ai_practice") && !log.contains("relayed"));
}

#[test]
fn a_clock_goes_over_to_the_pll_only_when_the_plan_leaves_it_open() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\nclock source=HSI; hclk=84");
    assert!(v["not_done"].to_string().contains("found no way") && !w.set.contains_key("mux"), "{v:#}");
    let v = send(&mut w, &mut s, "clock hclk=84");
    assert!(v["status"] == "applied" && w.set["mux"] == "PLLCLK" && w.set["hz"] == "84", "{v:#}");
}

#[test]
fn crystal_values_that_cubemx_spoiled_are_repaired() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let spoiled = |hse: &str| BTreeMap::from([("LSE".to_string(), "0.03277".to_string()), ("HSE".into(), hse.into())]);
    send(&mut w, &mut s, "new STM32F429ZIT6");
    w.set = spoiled("0.0000080");
    let v = send(&mut w, &mut s, "clock hclk=16");
    assert!(v["status"] == "applied" && w.set["HSE"] == "8" && w.set["LSE"] == "32.768" && w.get("RCC", "Low Speed Clock (LSE)").starts_with("Crystal"), "{v:#}");
    w.set = spoiled("0.00002458"); // 24.576 MHz, shown rounded: not guessed
    send(&mut w, &mut s, "clock hclk=16");
    assert_eq!(w.set["HSE"], "0.00002458");
}

#[test]
fn the_mode_part_gets_its_room_back_after_the_pins() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\nGPIO:\nSPI1: Mode=Transmit Only Master");
    assert!(v["status"] == "applied" && w.divider > 400, "{v:#}");
}

#[test]
fn pink_is_the_error_colour_only() {
    let img = |c: [u8; 3]| Picture { w: 10, h: 10, rgb: c.repeat(100) };
    let sees = |c| pink(&img(c), Rect::default(), [0, 0, 10, 10]);
    assert!(sees([255, 0, 128]) && !sees([255, 255, 255]) && !sees([255, 246, 204]) && !sees([255, 0, 0]));
}

#[test]
fn pins_are_found_on_a_package_with_four_sides_only() {
    let chip = |package: &str| Chip { package: package.into(), ..Default::default() };
    let at = |p: &str| pin_place(&chip("LQFP48"), p, [0.0, 0.0, 155.0, 155.0]).ok().unwrap();
    assert!(at("1").0 < 10 && at("13").1 > 145 && at("25").0 > 145 && at("37").1 < 10); // a pin on each side, against the clock
    assert!(pin_place(&chip("UFBGA100"), "A1", [0.0; 4]).is_err());
}

#[test]
fn a_spoiled_clock_is_taken_out_of_the_file_and_the_project_opened_again() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6");
    for (k, v) in [("RCC.ClockTypeARG", "ClockType"), ("RCC.OscillatorType", "OscillatorTypeHSI|OscillatorTypeHSE"), ("RCC.IPParameters", "ClockTypeARG,PLLN,OscillatorType"), ("RCC.PLLN", "10")] {
        w.set.insert(k.into(), v.into());
    }
    let file = own.0.join("a/a.ioc");
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nsave {}", file.display()));
    assert!(v["status"] == "applied" && steps(&v).contains(&"applied: open the saved project again"), "{v:#}");
    let good = without_spoiled_clock("RCC.ClockTypeARG=ClockType\nRCC.OscillatorType=OscillatorTypeHSI\nRCC.IPParameters=ClockTypeARG,PLLN,OscillatorType\nRCC.PLLN=10\n");
    assert_eq!(good.as_deref(), Some("RCC.IPParameters=PLLN\nRCC.PLLN=10\n"));
    assert!(without_spoiled_clock("RCC.IPParameters=PLLN\nRCC.PLLN=10\nRCC.ClockType=RCC_CLOCKTYPE_HCLK\n").is_none());
}

#[test]
fn paths_are_understood_as_any_shell_writes_them() {
    if cfg!(windows) {
        assert_eq!([full("/c/work/a.ioc"), full("/mnt/d/a.ioc"), full("\"C:\\work\\a.ioc\"")], ["C:/work/a.ioc", "D:/a.ioc", "C:/work/a.ioc"]);
    }
    assert!(full("~/a.ioc").ends_with("/a.ioc") && !full("~/a.ioc").contains('~'));
}
