//! A small CubeMX to try the runner on: some pages, lists, a table, a clock tree and dialogs, with a clock of its
//! own. It can lose clicks, crash, hang, lose track, or have a user in it.

use super::*;
use crate::{mx::Table, session::tests::own_folder};
use std::collections::{BTreeMap, VecDeque};

type Dialog = (&'static str, &'static str, &'static [&'static str]);

#[derive(PartialEq)]
enum Kind {
    List(&'static [&'static str]),
    Spin(&'static [&'static str]),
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
    ("ADC1", "Enable Regular Conversions", Param, "Disable", None),
    ("ADC1", "Number Of Conversion", Param, "1", None),
    ("ADC1", "Event Selection TRGO", Param, "Reset", None),
    ("ADC1", "Event Selection TRGO2", Param, "Reset", None),
    ("ADC1", "A > Ratio", Param, "1", None),
    ("ADC1", "A > Ratio Delay", Param, "1", None),
    ("ADC1", "B > Ratio", Param, "1", None),
    ("ADC1", "Rank 1", Param, "1", None),
    ("ADC1", "Rank 1 > Sampling Time", Param, "3", None),
    ("ADC1", "Rank 2", Param, "2", None),
    ("ADC1", "Rank 2 > Sampling Time", Param, "3", None),
    ("ADC1", "Injected > Rank 1", Param, "1", None),
    ("ADC1", "Injected > Rank 1 > Sampling Time", Param, "3", None),
    ("PWR", "Power Regulator", List(&["LDO", "SMPS"]), "LDO", None),
    ("RCC", "Low Speed Clock (LSE)", List(&["Disable", "BYPASS Clock Source", "Crystal/Ceramic Resonator"]), "Crystal/Ceramic Resonator", None),
    ("TSC", "Group 1 > Sampling", List(&["Disable", "G1_IO1", "G1_IO2"]), "Disable", None),
    ("TSC", "Group 1 > Shield", List(&["Disable", "G1_IO1", "G1_IO2"]), "Disable", None),
    ("TSC", "Group 4 > Sampling", List(&["Disable", "G4_IO1", "G4_IO2"]), "Disable", None),
    ("TSC", "Filter", Tick, "false", None),
    ("TSC", "Address valid", Tick, "false", None),
    ("TSC", "Software NSS", Tick, "false", None),
    ("TSC", "Width", Spin(&["Disable", "8 bits", "24 bits"]), "Disable", None),
    ("TSC", "Timing", Param, "0x10", Some(("SPI1", "Mode"))),
    ("TSC", "Timing Time (ns)", Param, "5", None),
    ("USBX", "FS > HID > MOUSE", Tick, "false", None),
    ("USBX", "FS > HID > KEYBOARD", Tick, "false", None),
    ("USBX", "HS > HID > MOUSE", Tick, "false", None),
    ("USBX", "HS > HID > KEYBOARD", Tick, "false", None),
    ("FMC", "Bank 1 > Chip Select", List(&["Disable", "NE1", "NE2"]), "Disable", None),
    ("FMC", "Bank 1 > Data", List(&["Disable", "8 bits", "16 bits"]), "Disable", None),
    ("FMC", "Bank 1 > Wait", List(&["Disable", "Asynchronous"]), "Disable", None),
    ("FMC", "Bank 1 > Lines", List(&["Disable", "4 bits", "5 bits"]), "Disable", None),
    ("FMC", "Bank 2 > Chip Select", List(&["Disable", "NE1", "NE2"]), "Disable", None),
    ("FMC", "Bank 2 > Data", List(&["Disable", "8 bits", "16 bits"]), "Disable", None),
    ("FMC", "Bank 2 > Wait", List(&["Disable", "Asynchronous"]), "Disable", None),
    ("FMC", "Bank 2 > Lines", List(&["Disable", "4 bits", "5 bits"]), "Disable", None),
    ("FMC", "Bank 3 > Chip Select", List(&["Disable", "NE1", "NE2"]), "Disable", None),
    ("FMC", "Bank 3 > Data", List(&["Disable", "8 bits", "16 bits"]), "Disable", None),
    ("FMC", "Bank 3 > Wait", List(&["Disable", "Asynchronous"]), "Disable", None),
    ("FMC", "Bank 3 > Lines", List(&["Disable", "4 bits", "5 bits"]), "Disable", None),
    ("FMC", "Late", Param, "8", None),
    ("SAI1", "SAI A > Mode", List(&["Disable", "Master", "Slave"]), "Disable", None),
    ("SAI1", "SAI A > Basic", Tick, "false", None),
    ("SAI1", "SAI B > Mode", List(&["Disable", "Master", "Slave"]), "Disable", None),
    ("SAI1", "SAI B > Basic", Tick, "false", None),
    ("SAI1", "Audio Mode", Param, "Master", Some(("SAI1", "SAI A > Mode"))),
    ("SAI1", "Data Size", Param, "8", None),
    ("SAI1", "Output Mode", Param, "Stereo", Some(("SAI1", "SAI A > Mode"))),
    ("TIM2", "Channel1", List(&["Disable", "Indirect"]), "Disable", Some(("TIM2", "Channel2"))),
    ("TIM2", "Channel2", List(&["Disable", "Direct"]), "Disable", None),
    ("TIM2", "One > Polarity", Param, "Rising", Some(("TIM2", "Channel1"))),
    ("TIM2", "Two > Polarity", Param, "Rising", Some(("TIM2", "Channel2"))),
    ("GPDMA1", "Channel 10 - 2 Words Internal FIFO", CHANNEL, "Disable", None),
    ("GPDMA1", "Channel 1 - 2 Words Internal FIFO", CHANNEL, "Disable", None),
    ("GPDMA1", "Channel 0 - 2 Words Internal FIFO", CHANNEL, "Disable", None),
    ("GPDMA1", "All Channels > Request", Param, "", None),
    ("GPDMA1", "CH0 > Request", Param, "SoftWare", None),
    ("GPDMA1", "CH0 > Circular Mode", Param, "Disable", None),
    ("GPDMA1", "CH0 > Direction", Param, "Peripheral To Memory", None),
    ("GPDMA1", "CH0 > Source Address Increment After Transfer", Param, "Disabled", None),
    ("GPDMA1", "CH0 > Destination Address Increment After Transfer", Param, "Disabled", None),
    ("GPDMA1", "CH1 > Request", Param, "SoftWare", None),
    ("GPDMA1", "CH1 > Direction", Param, "Peripheral To Memory", None),
    ("GPDMA1", "CH1 > Source Address Increment After Transfer", Param, "Disabled", None),
];
const CHANNEL: Kind = List(&["Disable", "Standard Request Mode"]);
const PAGES: [&str; 13] = ["ADC1", "FMC", "FREERTOS", "GPDMA1", "GPIO", "PWR", "RCC", "SAI1", "SPI1", "SYS", "TIM2", "TSC", "USBX"];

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
    /// The tab of the GPDMA page, and of the ADC page when it is set.
    channel: String,
    ranks: usize,
    injected: bool,
    unfolded: String,
    /// Sections that are folded, one entry for each click that it takes to open them.
    folded: Vec<&'static str>,
    chip: Option<Chip>,
    search: String,
    divider: i32,
    /// The groups of the Mode pane are open, and how far it is scrolled down.
    groups_open: bool,
    scrolled: i32,
    /// So many saves write an old number for the clock of a bus.
    old_clock: u32,
    list: String,
    focus: String,
    typed: String,
    fresh: bool,
    dialogs: VecDeque<Dialog>,
    pressed: Vec<String>,
    after_generate: Vec<Dialog>,
    acts: usize,
    snaps: usize,
    lose: Vec<&'static str>,
    /// So many saves leave the data size out of the file.
    forgets: u32,
    crash_at: Vec<usize>,
    health: Option<Health>,
    silent: f64,
    closed_by_user: bool,
    touched: bool,
    unreadable: bool,
    ask_to_save: Option<Dialog>,
    bare: u32,
    dead_clock: bool,
    red_clock: bool,
    /// The clock stays red, and CubeMX asks about it whenever its page opens.
    red_for_good: bool,
    /// The folder of the last project is gone; CubeMX says so when its page is left.
    no_drive: bool,
    /// Setting the first one brings the default of the second one back.
    resets: Option<(&'static str, &'static str)>,
    /// A value that CubeMX does not take before the clock is set.
    refuses: Option<&'static str>,
    /// A value that is no more than a pink cross.
    crossed: Option<&'static str>,
    user_until: f64,
    lost_track: bool,
    /// CubeMX loses track at this action.
    lose_at: usize,
    lost_for_good: bool,
    closed_page: &'static str,
    /// The dialog in front closes when it is read; this one follows a second later.
    fleeting: Option<(f64, Dialog)>,
    signs: Vec<(String, bool)>,
    no_refresh: bool,
    /// When set, Pinout view shows Best fit and paints a chip box here; Best fit resets it to [1231, 333, 1799, 901].
    chip_rect: Option<[i32; 4]>,
    /// Optional synthetic 1920x1080 RGB picture used by picture() instead of the default chip_rect border.
    custom_rgb: Option<Vec<u8>>,
    /// Number of snapshots a HCLK search keeps a modal "Searching..." dialog open before updating hz.
    search_ticks: u32,
    pending_hz: Option<String>,
    /// When set, setting (page, key) opens a notice dialog whose OK button reverts the value to old.
    revert_on_ok: Option<(&'static str, &'static str, &'static str)>,
    pending_revert: Option<(&'static str, &'static str, &'static str)>,
    /// Incremented whenever a genuinely new project is created; exposed as probe identity in windows().
    project_gen: u32,
    /// When true, Start Project keeps the old project open (like broken CubeMX in new-e903a) after Warning: New Project.
    keep_old_on_new: bool,
    /// When true, Pinout view shows TrustZone context radio button.
    tz_on: bool,
    /// Shared-leg pin popup simulation: (title, canvas_x, width, items) for each side-by-side list.
    popup_lists: Vec<(String, i32, i32, Vec<String>)>,
    /// Screen (left, top) of the whole popup group when open (left < area[0] simulates left-flip clipping).
    popup_pos: (i32, i32),
    popup_open: bool,
    /// Delay (seconds) before a pin click opens popup_lists; popup_open_at tracks when it becomes visible.
    popup_delay: f64,
    popup_open_at: Option<f64>,
    /// Delay to use only on the first pin click (subsequent clicks use popup_delay).
    popup_first_delay: f64,
    popup_clicks: usize,
    popup_closes: usize,
    /// Pin marked green after clicking its GPIO_Output row (name of list clicked).
    taken_pin: Option<String>,
    /// Number of mouse-wheel scrolls sent.
    scrolls: usize,
    /// Number of clicks on Best fit.
    best_fit_clicks: usize,
    /// Optional override for Configuration/Mode pane width (default 640).
    pane_width: i32,
    /// The pins in the GPIO list, twelve of them in view, and the selected one. The form of that pin is right under them.
    pins: Vec<&'static str>,
    pin: &'static str,
    pins_up: i32,
    /// The list is one of DMA requests. Their form is out of view until it is asked for.
    dma: bool,
    form_in_view: bool,
    /// That list is scrolled to its right columns, and the names are out of view.
    side: bool,
    /// The list cannot be scrolled.
    stuck: bool,
    /// The right part of the clock page is out of view.
    clock_cut: bool,
    /// More controls on the page.
    more: Vec<El>,
}

/// The name of a row of the Mode pane in SETTINGS, with the heading above it.
fn path(e: &El) -> String {
    if e.col_header.is_empty() { e.name.clone() } else { format!("{} > {}", e.col_header, e.name) }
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

    fn shows(&self, key: &str) -> String {
        if self.crossed == Some(key) { String::new() } else { self.get(&self.page, key) }
    }

    /// CubeMX puts a star before the name for a while.
    fn starred(&self, name: &str, key: Option<&str>) -> String {
        if key.is_some() && self.crossed == key { format!("* {name}") } else { name.into() }
    }

    fn put(&mut self, page: &str, key: &str, val: &str) {
        let need = SETTINGS.iter().find(|s| s.0 == page && s.1 == key).and_then(|s| s.4);
        if need.is_none_or(|(p, k)| self.get(p, k) != "Disable") {
            self.set.insert(format!("{page}.{key}"), val.into());
            if let Some((_, other)) = self.resets.filter(|(this, _)| *this == key) {
                self.set.remove(&format!("{page}.{other}"));
            }
            self.title = self.title.replace(".ioc:", ".ioc*:");
        }
    }

    fn dialog(&self) -> Option<&Dialog> {
        self.dialogs.front()
    }

    /// Every row of the Mode pane, in view or not: a list or tick box, or the heading of a group.
    fn mode_rows(&self) -> Vec<El> {
        let (mut out, mut group): (Vec<El>, &str) = (vec![], "");
        for (_, key, kind, ..) in SETTINGS.iter().filter(|s| s.0 == self.page && s.2 != Param && !self.lost_track) {
            let (above, name) = key.rsplit_once(" > ").unwrap_or(("", key));
            if above != group {
                group = above;
                out.extend((!above.is_empty()).then(|| el("tree item", above, "", [480, 0, 300, 20])));
            }
            let val = self.get(&self.page, key);
            let e = match kind {
                List(items) => El { row_label: name.into(), items: items.iter().map(|i| i.to_string()).collect(), ..el("combo box", name, &val, [500, 0, 300, 20]) },
                Spin(items) => El { row_label: name.into(), items: items.iter().map(|i| i.to_string()).collect(), ..el("spin box", name, &val, [500, 0, 300, 20]) },
                _ => El { checked_state: val, ..el("check box", name, "", [500, 0, 300, 20]) },
            };
            let mut e = El { col_header: above.into(), ..e };
            if self.page == "FMC" && name != "Chip Select" && self.get("FMC", &format!("{above} > Chip Select")) == "Disable" {
                e.states.clear();
                if name == "Lines" {
                    continue; // this one is not even there
                }
            }
            out.extend((above.is_empty() || self.groups_open).then_some(e));
        }
        for (i, e) in out.iter_mut().enumerate() {
            (e.rect.y, e.row) = (240 + 30 * i as i32 - self.scrolled, i as i32);
        }
        out
    }

    /// Rows of the table: the name, and the key of a value or nothing for the head of a section.
    fn params(&self) -> Vec<(&'static str, Option<&'static str>)> {
        let mut out = vec![];
        let hidden = |s: &Setting| match s.1.strip_prefix("Rank ").map(|r| r.split_at(1)) {
            Some((n, rest)) => n.parse::<usize>().unwrap() > self.ranks || !rest.is_empty() && self.unfolded != n,
            None if s.0 == "TIM2" => s.4.is_some_and(|(p, k)| self.get(p, k) == "Disable"),
            None => s.1 == "Number Of Conversion" && self.get("ADC1", "Enable Regular Conversions") != "Enable",
        };
        if self.page == "ADC1" && self.channel == "NVIC Settings" {
            return out;
        }
        for s in SETTINGS.iter().filter(|s| s.0 == self.page && s.2 == Param && !hidden(s) && !self.lost_track) {
            if s.0 == "GPDMA1" {
                out.extend(s.1.split_once(" > ").filter(|(tab, _)| *tab == self.channel).map(|(_, name)| (name, Some(s.1))));
            } else if let Some(name) = s.1.strip_prefix("Injected > ") {
                match name.split_once(" > ") {
                    _ if !self.injected => {}
                    None if self.folded.contains(&"Injected") => out.push(("Injected", None)),
                    _ if self.folded.contains(&"Injected") => {}
                    None => out.extend([("Injected", None), ("Rank", Some(s.1))]),
                    Some((_, name)) => out.extend(self.unfolded.ends_with("> Rank 1").then_some((name, Some(s.1)))),
                }
            } else if s.1.starts_with("Rank ") {
                out.push((s.1.split_once(" > ").map_or("Rank", |r| r.1), Some(s.1)));
            } else if let Some((section, name)) = s.1.split_once(" > ") {
                if !out.contains(&(section, None)) {
                    out.push((section, None));
                }
                out.extend((!self.folded.contains(&section)).then_some((name, Some(s.1))));
            } else {
                out.push((s.1, Some(s.1)));
            }
        }
        out
    }

    fn list_head(&self) -> &'static str {
        if self.dma { "DMA Request" } else { "Pin Name" }
    }

    fn priority(&self, pin: &str) -> String {
        Some(self.get(&self.page, &format!("{pin} Priority"))).filter(|p| !p.is_empty()).unwrap_or("Low".into())
    }

    /// The GPIO list as the helper gives it: a row is there when its middle is in view.
    fn pin_list(&self) -> Vec<El> {
        let (top, foot) = (self.divider + 60, self.divider + 300);
        let mut out = vec![el("table", "", "", [400, top, 600, foot - top])];
        for (i, pin) in self.pins.iter().enumerate() {
            let mut e = El { col_header: self.list_head().into(), row_label: pin.to_string(), row: i as i32, col: 0, ..el("table cell", pin, "", [400, top + 20 * i as i32 - self.pins_up, 300, 20]) };
            e.states.extend((self.pin == *pin).then(|| "selected".into()));
            let mut last = El { col_header: "Priority".into(), col: 2, rect: Rect { x: 700, ..e.rect }, name: self.priority(pin), states: vec!["enabled".into()], ..e.clone() };
            (if self.side { &mut e } else { &mut last }).states.push("hidden".into());
            if (top..foot).contains(&e.rect.cy()) {
                out.push(e);
                out.extend(self.dma.then_some(last));
            }
        }
        if self.dma && !self.pin.is_empty() {
            let val = Some(self.get(&self.page, self.pin)).filter(|v| !v.is_empty()).unwrap_or("Normal".into());
            let mut e = El { col_header: self.pin.into(), items: vec!["Normal".into(), "Circular".into()], ..el("combo box", "Mode", &val, [600, if self.form_in_view { foot + 20 } else { 1200 }, 100, 20]) };
            e.states.extend((!self.form_in_view).then(|| "hidden".into()));
            let mut add = el("push button", "Add", "", [420, if self.form_in_view { 300 } else { foot + 5 }, 60, 20]);
            add.states.extend(self.form_in_view.then(|| "hidden".into()));
            let mut tab = el("page tab", "DMA Settings", "", [400, self.divider + 25, 190, 20]);
            tab.states.push("selected".into());
            out.extend([add, tab]);
            if self.list.ends_with(" Priority") {
                out.extend(["Low", "High"].iter().enumerate().map(|(i, n)| El { row: i as i32, ..el("list item", n, "", [1100, 300 + 20 * i as i32, 200, 20]) }));
            } else if self.list == "Select" {
                out.push(el("list item", "NEW", "", [1100, 300, 200, 20]));
            } else if self.list == self.pin {
                out.extend(e.items.iter().enumerate().map(|(i, n)| El { row: i as i32, ..el("list item", n, "", [1100, 300 + 20 * i as i32, 200, 20]) }));
            }
            out.push(e);
        } else if !self.pin.is_empty() {
            let label = if self.focus == "User Label" { self.typed.clone() } else { self.get("GPIO", self.pin) };
            out.extend([el("label", "User Label", "", [420, foot + 20, 100, 20]), el("text", "User Label", &label, [600, foot + 20, 300, 20])]);
        }
        out
    }

    fn elements(&self) -> Vec<El> {
        let mut out = vec![];
        if let Some((title, text, buttons)) = self.dialog() {
            if self.bare > 0 && title.starts_with("TrustZone") {
                return out;
            }
            out.push(el("label", text, "", [700, 400, 300, 20]));
            out.extend(buttons.iter().enumerate().map(|(i, b)| {
                let mut e = el(if b.starts_with("I ") { "radio button" } else { "push button" }, b, "", [700 + 100 * i as i32, 600, 90, 20]);
                if *b == "Finish" && !self.typed.starts_with("I agree") {
                    e.states.clear();
                }
                e
            }));
            if [CHOOSER, "Save Project As", "New Project"].contains(title) {
                out.push(el("text", if *title == "New Project" { "PN_search" } else { "" }, &self.typed, [700, 500, 300, 20]));
            }
            if *title == "New Project" && self.typed.starts_with("STM32") {
                out.push(El { col_header: "Commercial Part No".into(), ..el("table cell", &self.typed, "", [700, 540, 200, 20]) });
            }
            return out;
        }
        out.push(el("push button", &format!("{} - Tools", self.title), "", [300, 60, 300, 20]));
        if ["Home", "Hidden", "Stuck"].contains(&self.tab.as_str()) {
            return out;
        }
        for (i, name) in TOPS.iter().take(if self.tab == "LPBAM" { 2 } else { 3 }).enumerate() {
            let mut tab = el("page tab", name, "", [400 * i as i32, 100, 390, 30]);
            tab.states.extend((self.tab == *name).then(|| "selected".into()));
            out.push(tab);
        }
        out.push(el("push button", "GENERATE CODE", "", [1700, 60, 100, 20]));
        if self.tab == "Clock Configuration" && !self.lost_track {
            let mut issues = el("push button", "Resolve Clock Issues", "", [800, 170, 150, 20]);
            issues.states.retain(|_| self.red_clock);
            out.push(issues);
            let clock = |k: &str, new: &str| if k == "hz" && self.dead_clock { "0".into() } else { self.set.get(k).cloned().unwrap_or(new.into()) };
            for (osc, y) in [("HSE", 350), ("LSE", 250)] {
                out.extend([el("text", "", osc, [300, y, 40, 20]), el("text", osc, &clock(osc, if osc == "HSE" { "8" } else { "32.768" }), [200, y, 60, 20])]);
            }
            out.push(el("label", "System Clock Mux", "", [600, 300, 100, 16]));
            for (i, src) in ["HSI", "PLLCLK"].iter().enumerate() {
                let y = 320 + 45 * i as i32;
                let on = clock("mux", "HSI") == *src;
                out.extend([el("label", src, "", [600, y, 40, 16]), El { checked_state: on.to_string(), ..el("radio button", "", "", [650, y + 5, 16, 16]) }]);
            }
            out.push(el("label", "LPTIM1 Clock Mux", "", [1370, 565, 110, 16]));
            for (i, src) in ["MSIK", "LSE"].iter().enumerate() {
                let y = 585 + 25 * i as i32;
                let on = clock("lptim1_mux", "MSIK") == *src;
                out.extend([el("label", src, "", [1380, y, 40, 16]), El { checked_state: on.to_string(), ..el("radio button", "", "", [1425, y + 4, 16, 16]) }]);
                out.last_mut().unwrap().states.extend(self.clock_cut.then(|| "hidden".into()));
            }
            for (i, (name, role, value)) in [("SYSCLK (MHz)", "text", clock("hz", "16")), ("AHB Prescaler", "combo box", "/ 1".into()), ("HCLK (MHz)", "text", clock("hz", "16"))].into_iter().enumerate() {
                let x = 800 + 100 * i as i32;
                out.extend([el("label", name, "", [x, 300, 90, 16]), el(role, name, if self.focus == name { &self.typed } else { &value }, [x, 320, 60, 16])]);
            }
            return out;
        }
        if self.tab == "Project Manager" {
            out.push(El { items: vec!["EWARM".into(), "CMake".into()], ..el("combo box", "", "CMake", [600, 400, 200, 20]) });
            if !self.file.is_empty() {
                let folder = Path::new(&self.file).parent().unwrap();
                for (i, (name, value)) in [("Project Location", folder.parent().unwrap()), ("Toolchain Folder Location", folder)].into_iter().enumerate() {
                    out.extend([el("label", name, "", [300, 200 + 50 * i as i32, 100, 20]), el("text", name, &value.to_string_lossy(), [600, 200 + 50 * i as i32, 400, 20])]);
                }
            }
        }
        if self.tab != "Pinout & Configuration" {
            return out;
        }
        // the box is 360 wide, but the pane beside it covers all of it that is right of 194
        let items = if self.search.is_empty() { PAGES.map(String::from).to_vec() } else { vec![] };
        out.push(El { items, ..el("combo box", "FindPeripheralComboBox", &self.search, [34, 180, 360, 20]) });
        let hits = PAGES.iter().filter(|p| self.focus == "search" && !self.search.is_empty() && p.to_lowercase().starts_with(&self.search.to_lowercase()));
        out.extend(hits.enumerate().map(|(i, p)| El { row: i as i32, ..el("list item", p, "", [34, 200 + 20 * i as i32, 150, 20]) }));
        let pw = if self.pane_width > 0 { self.pane_width } else { 640 };
        out.push(el("label", &format!("{} Mode and Configuration", self.page), "", [400, 180, pw, 20]));
        out.push(el("label", "Mode", "", [400, 200, pw, 20]));
        out.push(el("label", "Configuration", "", [400, self.divider, pw, 20]));
        if self.chip_rect.is_some() {
            out.push(el("toggle button", "Pinout view", "", [1387, 183, 129, 28]));
            out.push(el("push button", "Best fit", "", [(400 + pw + 84).max(800), 1013, 64, 40]));
        }
        if self.popup_open {
            for (title, cx, cw, items) in &self.popup_lists {
                out.push(el("label", title, "", [*cx + *cw / 2, -8376, 25, 18]));
                for (i, item) in items.iter().enumerate() {
                    out.push(el("list item", item, "", [*cx, -8358 + 18 * i as i32, *cw, 18]));
                }
            }
        }
        if self.tz_on {
            out.push(el("radio button", "PA5 [Cortex-M33 non secure]", "", [20, 220, 140, 20]));
        }
        for e in self.mode_rows().into_iter().filter(|e| e.rect.y > 224 && e.rect.y + 20 < self.divider) {
            if self.list == path(&e) && !self.list.is_empty() {
                out.extend(e.items.iter().enumerate().map(|(i, n)| El { row: i as i32, ..el("list item", n, "", [1100, 300 + 20 * i as i32, 200, 20]) }));
            }
            out.push(e);
        }
        out.extend(if self.pins.is_empty() { vec![] } else { self.pin_list() });
        out.extend(self.more.clone());
        let on = |n: &&&str| self.page == "GPDMA1" && (**n == "All Channels" || self.get("GPDMA1", &format!("Channel {} - 2 Words Internal FIFO", &n[2..])).starts_with("Standard"));
        for (i, name) in ["All Channels", "CH1", "CH0"].iter().filter(on).enumerate() {
            let mut tab = el("page tab", name, "", [400 + 100 * i as i32, self.divider + 25, 90, 20]);
            tab.states.extend((self.channel == *name).then(|| "selected".into()));
            out.push(tab);
        }
        for (i, name) in ["Parameter Settings", "NVIC Settings"].iter().enumerate().filter(|_| self.page == "ADC1" && self.channel.ends_with("Settings")) {
            let mut tab = el("page tab", name, "", [400 + 200 * i as i32, self.divider + 25, 190, 20]);
            tab.states.extend((self.channel == *name).then(|| "selected".into()));
            out.push(tab);
        }
        for (i, (name, key)) in self.params().into_iter().enumerate() {
            let y = self.divider + 60 + 20 * i as i32;
            let name = &self.starred(name, key);
            out.push(El { row_label: name.into(), col: 0, ..el("table cell", name, "", [400, y, 300, 20]) });
            // the helper leaves out a cell without a text
            let value = key.map_or(String::new(), |k| self.shows(k));
            out.extend((!value.is_empty()).then(|| El { row_label: name.into(), col: 1, ..el("table cell", "", &value, [700, y, 300, 20]) }));
        }
        out
    }

    fn load(&mut self, path: &str) {
        self.set = self.disk.get(path).cloned().unwrap_or_default();
        (self.file, self.tab, self.lost_track) = (path.into(), "Pinout & Configuration".into(), self.lost_for_good);
        self.title = format!("STM32CubeMX {}: STM32F429ZITx", Path::new(path).file_name().unwrap().to_string_lossy());
    }

    fn save(&mut self) {
        let path = self.file.clone();
        let own: String = self.set.iter().filter(|(k, _)| self.forgets == 0 || !k.ends_with(".Data Size")).map(|(k, v)| format!("{k}={v}\n")).collect();
        self.forgets = self.forgets.saturating_sub(1);
        // the modes have the names that ST's file gives them
        let sai = [("SAI A > Mode=Master", "A1"), ("SAI A > Mode=Slave", "A2"), ("SAI A > Basic=true", "AB"), ("SAI B > Mode=Master", "B1"), ("SAI B > Mode=Slave", "B2"), ("SAI B > Basic=true", "BB")];
        let mut modes: Vec<(String, &str, String)> = sai.iter().map(|(m, name)| (format!("SAI1.{m}"), "SAI1", name.to_string())).collect();
        let fmc = [("Chip Select", ["NE1", "NE2"]), ("Data", ["8 bits", "16 bits"]), ("Wait", ["Asynchronous", ""]), ("Lines", ["4 bits", "5 bits"])];
        modes.extend((1..4).flat_map(|b| fmc.iter().flat_map(move |(k, vals)| (0..2).map(move |i| (format!("FMC.Bank {b} > {k}={}", vals[i]), "FMC", format!("{}{b}{i}", &k[..1]))))));
        let own: String = own.lines().map(|l| modes.iter().find(|(m, ..)| l == m).map_or(format!("{l}\n"), |(_, ip, name)| format!("{l}\n{ip}.VirtualMode-{name}={name}\n"))).collect();
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        let clock = if self.old_clock > 0 { "RCC.HCLKFreq_Value=160000000\nRCC.APB1Freq_Value=80000000\n" } else { "" };
        std::fs::write(&path, format!("{clock}Mcu.Family=STM32F4\nMcu.CPN=STM32F429ZIT6\nMxCube.Version=6.18.0\nMcu.IP0=SPI1\nMcu.IP1=TSC\nMcu.IP2=SAI1\nMcu.IP3=FMC\nPA13.Signal=SWDIO\n{own}")).unwrap();
        // two saves within one tick of the real clock would have the same time
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs_f64(self.t);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        self.disk.insert(path.clone(), self.set.clone());
        self.title = format!("STM32CubeMX {}: STM32F429ZITx", Path::new(&path).file_name().unwrap().to_string_lossy());
    }

    fn press(&mut self, button: &str) {
        let (title, ..) = self.dialogs.pop_front().unwrap();
        self.pressed.push(format!("{title}: {button}"));
        if title == "New Project" {
            if self.keep_old_on_new {
                self.dialogs.push_back(("Warning: New Project", "Project Untitled has been modified would you like to save the project ?", &["Yes", "No", "Cancel"]));
                return;
            }
            let trustzone: Option<Dialog> = (self.bare > 0).then_some(("TrustZone feature available", "Do you want to create a new project :", &["No", "Yes"]));
            let next_gen = self.project_gen + 1;
            *self = Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), set: BTreeMap::new(), file: String::new(), tab: "Pinout & Configuration".into(), page: "SYS".into(), lost_track: false, project_gen: next_gen, ..std::mem::take(self) };
            self.dialogs.extend(trustzone);
        } else if let Some((page, key, old)) = self.pending_revert.take() {
            self.set.insert(format!("{page}.{key}"), old.into());
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        let row = |k: &str| self.divider + 60 + 20 * self.params().iter().position(|p| p.1 == Some(k)).map_or(-99, |i| i as i32);
        if self.dialog().is_none() && self.crossed.is_some_and(|k| (700..1000).contains(&x) && (row(k)..row(k) + 20).contains(&y)) {
            self.crossed = None;
            self.dialogs.extend([("Parameter Error", "The old value is wrong", &["OK"][..]); 2]);
            return;
        }
        if !self.popup_lists.is_empty() {
            let pw = if self.pane_width > 0 { self.pane_width } else { 640 };
            let area0 = (400 + pw + 10).max((400 + pw + 84).max(800) - 74);
            if self.popup_open {
                let first_x = self.popup_lists.iter().map(|l| l.1).min().unwrap_or(0);
                // Check if click landed inside a visible list's GPIO_Output row
                for (title, cx, cw, items) in &self.popup_lists {
                    let sx = self.popup_pos.0 + 2 + (*cx - first_x);
                    let sy = self.popup_pos.1 + 20;
                    if x >= sx.max(area0) && x < sx + *cw && y >= sy && y < sy + 18 * items.len() as i32 {
                        let idx = ((y - sy) / 18) as usize;
                        if items.get(idx).is_some_and(|s| s == "GPIO_Output") {
                            self.taken_pin = Some(title.clone());
                        }
                        self.popup_open = false;
                        return;
                    }
                }
                if x < area0 + 60 && y < 260 {
                    self.popup_open = false;
                    self.popup_open_at = None;
                    self.popup_closes += 1;
                    return;
                }
                // Clicking a pin while a popup is already open closes it (as CubeMX does)
                self.popup_open = false;
                self.popup_open_at = None;
                return;
            }
            if let Some([l, t, r, b]) = self.chip_rect
                && (l..r).contains(&x)
                && (t..b).contains(&y)
            {
                self.popup_clicks += 1;
                let delay = if self.popup_clicks == 1 && self.popup_first_delay > 0.0 { self.popup_first_delay } else { self.popup_delay };
                if delay > 0.0 {
                    self.popup_open_at = Some(self.t + delay);
                } else {
                    self.popup_open = true;
                }
                return;
            }
        }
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
            "push button" if e.name.ends_with(" - Tools") => match self.tab.as_str() {
                "Home" | "LPBAM" => self.tab = "Tools".into(),
                "Stuck" => {}
                _ => self.tab = "Hidden".into(),
            },
            "push button" if e.name == "Add" => {
                assert!(!e.is("hidden"), "a click on nothing");
                self.pins.push("Select");
            }
            "push button" if e.name == "Best fit" => {
                self.best_fit_clicks += 1;
                self.chip_rect = Some([1231, 333, 1799, 901]);
            }
            "push button" => self.dialogs.extend(self.after_generate.drain(..)),
            "page tab" if e.rect.y > 200 => self.channel = e.name,
            "page tab" if self.tab == "LPBAM" => {} // these are its own
            "page tab" => {
                if self.no_drive && self.tab == "Project Manager" && e.name != self.tab {
                    self.dialogs.push_back(("Project Manager Settings", "The Project Location path is invalid. The Drive [P:] does not exist in your system", &["OK"]));
                }
                if self.red_for_good && self.tab != e.name && e.name.starts_with("Clock") {
                    self.dialogs.push_back(("Clock configuration", "Do you want to run automatic clock issues solver ?", &["Yes", "No"]));
                }
                self.red_clock &= self.red_for_good || self.tab == e.name || !e.name.starts_with("Clock");
                self.tab = e.name;
            }
            "text" => (self.focus, self.fresh) = (if e.name.is_empty() { "field".into() } else { e.name }, false),
            "combo box" if e.name == "FindPeripheralComboBox" => self.focus = if x < 194 { "search".into() } else { String::new() },
            "combo box" => self.list = if self.dma { e.col_header } else { path(&e) },
            "spin box" => (self.focus, self.typed) = (path(&e), e.value),
            "radio button" if self.dialog().is_some() => self.typed = e.name,
            "radio button" => {
                assert!(!e.is("hidden"), "a click on nothing");
                if e.rect.x > 1000 {
                    let src = if e.rect.y < 600 { "MSIK" } else { "LSE" };
                    self.set.insert("lptim1_mux".into(), src.into());
                } else {
                    let src = if e.rect.y < 350 { "HSI" } else { "PLLCLK" };
                    self.old_clock = self.old_clock.saturating_sub(self.set.contains_key("mux") as u32);
                    self.dead_clock &= self.set.get("mux").is_some_and(|m| m == src);
                    self.set.insert("mux".into(), src.into());
                }
            }
            "check box" => {
                let on = self.get(&self.page, &path(&e)) != "true";
                let page = self.page.clone();
                self.put(&page, &path(&e), &on.to_string());
                if let Some((p, k, old)) = self.revert_on_ok.filter(|(p, k, _)| *p == page && *k == path(&e)) {
                    self.pending_revert = Some((p, k, old));
                    self.dialogs.push_back(("Notice", "Reverted by CubeMX", &["OK"]));
                }
            }
            "list item" if list == "Select" => {
                self.pins.retain(|p| *p != "Select");
                self.pins.push("NEW");
                self.pin = "NEW";
            }
            "list item" if !list.is_empty() => {
                let page = self.page.clone();
                self.put(&page, &list, &e.name);
                if let Some((p, k, old)) = self.revert_on_ok.filter(|(p, k, _)| *p == page && *k == list) {
                    self.pending_revert = Some((p, k, old));
                    self.dialogs.push_back(("Notice", "Reverted by CubeMX", &["OK"]));
                }
            }
            "list item" if was == "search" => {
                if !self.lost_track && self.closed_page != e.name {
                    (self.page, self.groups_open, self.scrolled) = (e.name, false, 0);
                }
                self.search = String::new();
            }
            "table cell" if e.col_header == "Priority" => {
                assert!(!e.is("hidden"), "a click on nothing");
                self.list = format!("{} Priority", e.row_label);
            }
            "table cell" if e.col_header == self.list_head() => {
                assert!(!e.is("hidden"), "a click on nothing");
                self.pin = self.pins[e.row as usize];
                self.list = if self.pin == "Select" { "Select".into() } else { String::new() };
            }
            "table cell" if self.folded.contains(&e.name.as_str()) => {
                let i = self.folded.iter().position(|f| *f == e.name).unwrap();
                self.folded.remove(i);
            }
            "table cell" if e.name == "Rank" => {
                let row = (e.rect.y - self.divider - 60) / 20;
                self.unfolded = self.params()[row as usize].1.unwrap_or("")[5..].into();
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
            Some(CHOOSER) => {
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
                    if self.search_ticks > 0 {
                        self.pending_hz = Some(typed);
                        self.dialogs.push_back(("Searching", "Searching solution...", &["Cancel"]));
                    } else {
                        self.set.insert("hz".into(), typed);
                    }
                } else {
                    self.dialogs.push_back(("Clock Wizard", "No solution found using the current selected sources", &["Ok", "Cancel"]));
                }
                self.focus = String::new();
            }
            None if self.focus == "User Label" => {
                self.set.insert(format!("GPIO.{}", self.pin), typed);
                self.focus = String::new();
            }
            None if ["HSE", "LSE"].contains(&self.focus.as_str()) => {
                if self.focus == "HSE" || self.get("RCC", "Low Speed Clock (LSE)").starts_with("BYPASS") {
                    self.set.insert(self.focus.clone(), typed);
                }
            }
            None if self.refuses == Some(self.focus.as_str()) && !self.set.contains_key("mux") => {
                self.dialogs.push_back(("Parameter Error", "It cannot be so. Please set Prescaler more than 6", &["OK"]));
            }
            None if !self.focus.is_empty() && self.focus != "search" => {
                let (page, focus) = (self.page.clone(), self.focus.clone());
                self.put(&page, &focus, &typed);
                if let Some((p, k, old)) = self.revert_on_ok.filter(|(p, k, _)| *p == page && *k == focus) {
                    self.pending_revert = Some((p, k, old));
                    self.dialogs.push_back(("Notice", "Reverted by CubeMX", &["OK"]));
                }
            }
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
    fn snap(&mut self, title: &str, tables: bool) -> Option<Snap> {
        self.snaps += 1;
        self.t += 0.01;
        if let Some(at) = self.popup_open_at
            && self.t >= at
        {
            self.popup_open = true;
            self.popup_open_at = None;
        }
        match self.fleeting {
            Some((0.0, next)) if title.starts_with("Generating") => {
                self.dialogs.pop_front();
                self.fleeting = Some((self.t + 1.0, next));
            }
            Some((at, next)) if at > 0.0 && self.t > at => {
                self.dialogs.push_back(next);
                self.fleeting = None;
            }
            _ => {}
        }
        if self.search_ticks > 0 && self.dialog().is_some_and(|d| d.0 == "Searching") {
            self.search_ticks -= 1;
            if self.search_ticks == 0 {
                self.dialogs.pop_front();
                if let Some(hz) = self.pending_hz.take() {
                    self.set.insert("hz".into(), hz);
                }
            }
        }
        self.bare = self.bare.saturating_sub(self.dialog().is_some_and(|d| d.0.starts_with("TrustZone")) as u32);
        if self.health.is_some() || self.unreadable {
            return None;
        }
        let win = |title: &str, is_dialog| Win { title: title.into(), is_dialog, is_popup: false, rect: Rect { x: 0, y: 0, width: 1920, height: 1080 } };
        let mut s = Snap { ok: true, elements: self.elements(), windows: vec![win(&self.title, false)], ..Default::default() };
        s.windows.extend(self.dialog().map(|d| win(d.0, true)));
        s.rows = if tables && self.dialog().is_none() && self.tab.starts_with("Pinout") { self.mode_rows() } else { vec![] };
        if tables && self.dialog().is_none() && self.tab.starts_with("Pinout") {
            let cells = |(i, (name, key)): (usize, (&str, Option<&str>))| {
                let y = self.divider + 70 + 20 * i as i32;
                let val = key.map_or(String::new(), |k| self.shows(k));
                let name = self.starred(name, key);
                let locked = key == Some("Timing") && self.get("SPI1", "Mode") == "Disable";
                vec![Cell { name: name.clone(), text: name, screen_y: y, row: i as i32, ..Default::default() }, Cell { text: val.clone(), value: val, editable: key.is_some() && !locked, screen_y: y, row: i as i32, col: 1, ..Default::default() }]
            };
            s.tables = vec![Table { table_rect: Rect { x: 400, y: self.divider + 60, width: 600, height: 400 }, rows: self.params().into_iter().enumerate().map(cells).collect(), ..Default::default() }];
            if self.page == "GPIO" && self.get("SPI1", "Mode") != "Disable" {
                let cell = |head: &str, text: &str| Cell { col_header: head.into(), name: text.into(), screen_y: self.divider + 70, ..Default::default() };
                s.tables.push(Table { headers: vec!["Pin Name".into()], rows: vec![vec![cell("Pin Name", "PB1"), cell("Signal on Pin", "SPI1_SCK")]], ..s.tables[0].clone() });
            }
            if !self.pins.is_empty() {
                let cell = |i: usize, head: &str, text: String| Cell { col_header: head.into(), name: text, selected: self.pin == self.pins[i], screen_y: self.divider + 70 + 20 * i as i32 - self.pins_up, row: i as i32, ..Default::default() };
                let rows = (0..self.pins.len()).map(|i| vec![cell(i, self.list_head(), self.pins[i].into()), cell(i, "User Label", self.get("GPIO", self.pins[i])), Cell { col: 2, ..cell(i, "Priority", self.priority(self.pins[i])) }]).collect();
                s.tables = vec![Table { headers: vec![self.list_head().into(), "User Label".into()], rows, table_rect: s.tables[0].table_rect }];
            }
            // the list on the left reaches under the pane
            let cell = |text: &str| Cell { name: text.into(), text: text.into(), editable: true, ..Default::default() };
            s.tables.push(Table { table_rect: Rect { x: 300, y: 220, width: 300, height: 700 }, rows: vec![vec![cell("Baud Rate"), cell("1")]], ..Default::default() });
        }
        Some(s)
    }
    fn windows(&mut self, probe: &str) -> Option<Snap> {
        let mut s = self.snap("", false)?;
        if probe == "FindPeripheralComboBox" && self.tab.starts_with("Pinout") && !self.lost_track {
            s.elements.retain(|e| e.name != probe);
            s.elements.push(el("probe", probe, &format!("gen{}", self.project_gen), [0, 0, 1, 1]));
        }
        Some(s)
    }
    fn focused(&mut self) -> Option<El> {
        if let Some(e) = self.mode_rows().into_iter().find(|e| e.role == "spin box" && path(e) == self.focus) {
            return Some(el("text", "", &self.typed, [e.rect.x, e.rect.y, 200, 20]));
        }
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
        if self.acts == self.lose_at {
            (self.lost_track, self.page) = (true, "SYS".into());
        }
        if self.crash_at.first() == Some(&self.acts) {
            self.crash_at.remove(0);
            self.health = Some(if self.closed_by_user { Health::Closed } else { Health::Gone });
        }
        if self.health.is_some() {
            return Err("CubeMX does not answer.".into());
        }
        match act {
            Act::Click { x, y, .. } => self.click(*x, *y),
            Act::Drag { x, x2, y2, .. } => {
                if *x2 < *x {
                    self.pane_width = (*x2 - 400).max(300);
                    // Narrowing the pane moves the chip left so the popup fits unclipped to the right
                    self.popup_pos.0 = 1180;
                    self.chip_rect = Some([1165, 533, 1399, 700]);
                } else {
                    self.divider = *y2;
                }
            }
            Act::Scroll { .. } => {
                self.scrolls += 1;
                if let Some([l, t, r, b]) = self.chip_rect {
                    self.chip_rect = Some([l + 20, t + 15, r - 20, b - 15]);
                }
            }
            Act::ShowCell { row, col, .. } => {
                self.side = self.dma && !self.stuck && *col == 2;
                let (top, foot, y) = (self.divider + 60, self.divider + 300, self.divider + 60 + 20 * row - self.pins_up);
                self.pins_up += if self.pins.is_empty() || self.stuck { 0 } else { (y + 60 - foot).max(0) + (y - 40 - top).min(0) }; // with its neighbours
                self.pins_up = self.pins_up.max(0);
            }
            Act::ShowRow(rect) => self.scrolled += (rect.bottom() + 25 - self.divider).max(0) + (rect.y - 230).min(0),
            Act::Show(r) if self.more.iter().any(|e| e.rect == *r) => {
                let y = self.divider + 340;
                self.more.iter_mut().for_each(|e| (e.rect.x, e.rect.y, e.states) = (600, y, vec!["enabled".into()]));
            }
            Act::Show(r) if self.dma && r.y == 1200 => self.form_in_view = true,
            Act::Show(r) if self.clock_cut && r.x == 1425 => self.clock_cut = false,
            Act::Show(r) if self.dma && r.y == 300 => self.form_in_view = false,
            Act::Show(_) => return Err("nothing to scroll at this point".into()),
            Act::Unfold { .. } => self.groups_open = true,
            Act::Refresh(on) => self.no_refresh = !on,
            Act::Type(text) => {
                assert!(!self.focus.is_empty() || !self.dialogs.is_empty(), "{text} is typed, but the cursor is in no field that can be seen");
                let field = if self.focus == "search" { &mut self.search } else { &mut self.typed };
                if std::mem::take(&mut self.fresh) {
                    field.clear();
                }
                field.push_str(text);
            }
            Act::Paste(text) => {
                assert!(!self.focus.is_empty() || !self.dialogs.is_empty(), "{text} is pasted, but the cursor is in no field that can be seen");
                let field = if self.focus == "search" { &mut self.search } else { &mut self.typed };
                *field = text.clone();
            }
            Act::Keys(k) => match k.as_str() {
                "ctrl+a" => self.fresh = true,
                "enter" => self.enter(),
                "esc" => self.list = String::new(),
                "ctrl+s" if self.file.is_empty() => (self.typed, _) = (String::new(), self.dialogs.push_back(("Save Project As", "Folder", &["Save"]))),
                "ctrl+s" => self.save(),
                "ctrl+n" if !self.no_refresh => panic!("CubeMX would read its whole catalogue again"),
                "ctrl+n" => (self.typed, _) = (String::new(), self.dialogs.push_back(("New Project", "", &["Start Project"]))),
                "ctrl+l" => {
                    self.dialogs.extend(self.ask_to_save.take());
                    (self.typed, _) = (String::new(), self.dialogs.push_back((CHOOSER, "File", &["Open", "Cancel"])));
                }
                _ => {}
            },
        }
        Ok(())
    }
    fn picture(&mut self) -> Option<Picture> {
        if let Some(rgb) = &self.custom_rgb {
            return Some(Picture { ox: 0, oy: 0, w: 1920, h: 1080, rgb: rgb.clone() });
        }
        let mut rgb = vec![255; 1920 * 1080 * 3];
        if let Some(tab) = self.elements().iter().find(|e| self.red_clock && self.tab != "LPBAM" && e.role == "page tab" && e.name == TOPS[1]) {
            for y in tab.rect.y..tab.rect.bottom() {
                let at = ((y * 1920 + tab.rect.x + 30) * 3) as usize;
                rgb[at..at + 60].copy_from_slice(&[230, 0, 126].repeat(20));
            }
        }
        if let Some([l, t, r, b]) = self.chip_rect {
            let pin_c = if self.taken_pin.is_some() { [0, 204, 68] } else { PIN_COLOURS[0] };
            for y in t.max(0)..b.min(1080) {
                for x in l.max(0)..r.min(1920) {
                    if self.taken_pin.is_some() || y == t || y == b - 1 || x == l || x == r - 1 {
                        let at = ((y * 1920 + x) * 3) as usize;
                        rgb[at..at + 3].copy_from_slice(&pin_c);
                    }
                }
            }
        }
        if self.popup_open && !self.popup_lists.is_empty() {
            let pw = if self.pane_width > 0 { self.pane_width } else { 640 };
            let area0 = (400 + pw + 10).max((400 + pw + 84).max(800) - 74);
            let first_x = self.popup_lists.iter().map(|l| l.1).min().unwrap_or(0);
            let last_r = self.popup_lists.iter().map(|l| l.1 + l.2).max().unwrap_or(0);
            let total_w = last_r - first_x + 4;
            let (px, py) = self.popup_pos;
            let mut put = |x: i32, y: i32, c: [u8; 3]| {
                if (area0..1920).contains(&x) && (217..1009).contains(&y) {
                    let at = ((y * 1920 + x) * 3) as usize;
                    rgb[at..at + 3].copy_from_slice(&c);
                }
            };
            // Top border (2px) and title bar (18px) across the whole multi-list popup
            for x in px..px + total_w {
                for y in py..py + 2 {
                    put(x, y, [79, 82, 81]);
                }
                for y in py + 2..py + 20 {
                    put(x, y, [238, 238, 238]);
                }
            }
            for (_, cx, cw, items) in &self.popup_lists {
                let lx = px + 2 + (*cx - first_x);
                let h = 18 * items.len() as i32;
                // Side borders and white interior + dark text strokes inside each row + dark bottom border
                for y in py + 20..py + 20 + h {
                    put(lx - 2, y, [79, 82, 81]);
                    put(lx - 1, y, [79, 82, 81]);
                    put(lx + *cw, y, [79, 82, 81]);
                    put(lx + *cw + 1, y, [79, 82, 81]);
                    for x in lx..lx + *cw {
                        put(x, y, [255, 255, 255]);
                    }
                }
                // Paint dark text glyphs (starting at lx + 16, leaving white margin at lx..lx+15 and row top padding)
                for row in 0..items.len() as i32 {
                    let ry = py + 20 + 18 * row;
                    for dy in 5..14 {
                        for dx in (16..(*cw - 6)).step_by(3) {
                            put(lx + dx, ry + dy, [51, 51, 51]);
                        }
                    }
                }
                for x in lx - 2..lx + *cw + 2 {
                    put(x, py + 20 + h, [79, 82, 81]);
                    put(x, py + 20 + h + 1, [79, 82, 81]);
                }
            }
        }
        Some(Picture { ox: 0, oy: 0, w: 1920, h: 1080, rgb })
    }
    fn silent(&mut self) -> f64 {
        self.silent
    }
    fn health(&mut self) -> Health {
        self.t += 0.1;
        self.health.unwrap_or(Health::Fine)
    }
    fn user_idle(&mut self) -> f64 {
        if self.t < self.user_until { 0.0 } else { 1e9 }
    }
    fn only_ours(&mut self) -> bool {
        !self.touched
    }
    fn sign(&mut self, text: &str, asks: bool, _: u32) {
        self.signs.push((text.into(), asks));
    }
    fn token(&self) -> String {
        self.starts.to_string()
    }
    fn restart(&mut self) -> Result<(), String> {
        let old = std::mem::take(self);
        *self = Fake { starts: old.starts + 1, t: old.t, acts: old.acts, crash_at: old.crash_at, disk: old.disk, signs: old.signs, chip: old.chip, ..Fake::new() };
        Ok(())
    }
    fn chip(&self, _: &str) -> Result<Chip, String> {
        self.chip.clone().ok_or("no chip".into())
    }
    fn names(&self, _: &str) -> Option<Rc<check::Names>> {
        Some(Rc::new(check::Names::parse(
            r#"<RefParameter Name="Data Size" Comment="Data Size" DefaultValue="8" Type="integer"/><RefParameter Name="Late" Comment="Late" DefaultValue="8" Type="integer"/><RefParameter Name="Polarity" Comment="Polarity" DefaultValue="0" Type="integer"/>
            <Mode Name="F" UserName="Filter"><Mode Name="F_on" UserName="Activated"/></Mode><Mode Name="A" UserName="Address"><Mode Name="A8" UserName="8 bits"/></Mode>
            <Mode Name="N" UserName="NSS Management"><Mode Name="N_soft" UserName="Software NSS"/><Mode Name="N_hard" UserName="Hardware NSS"/></Mode>
            <Mode Name="SA" UserName="SAI A"><Mode Name="AM" UserName="Mode"><Mode Name="A1" UserName="Master"/><Mode Name="A2" UserName="Slave"/></Mode><Mode Name="AP" UserName="I2S/PCM Protocol"><Mode Name="AB" UserName="Basic"/></Mode></Mode>
            <Mode Name="SB" UserName="SAI B"><Mode Name="BM" UserName="Mode"><Mode Name="B1" UserName="Master"/><Mode Name="B2" UserName="Slave"/></Mode><Mode Name="BP" UserName="I2S/PCM Protocol"><Mode Name="BB" UserName="Basic"/></Mode></Mode>
            <Mode Name="K1" UserName="Bank 1"><Mode Name="C1" UserName="Chip Select"><Mode Name="C10" UserName="NE1"/><Mode Name="C11" UserName="NE2"/></Mode><Mode Name="D1" UserName="Data"><Mode Name="D10" UserName="8 bits"/><Mode Name="D11" UserName="16 bits"/></Mode><Mode Name="W1" UserName="Wait"><Mode Name="W10" UserName="Asynchronous"/></Mode><Mode Name="L1" UserName="Lines"><Mode Name="L10" UserName="4 bits"/><Mode Name="L11" UserName="5 bits"/></Mode></Mode>
            <Mode Name="K2" UserName="Bank 2"><Mode Name="C2" UserName="Chip Select"><Mode Name="C20" UserName="NE1"/><Mode Name="C21" UserName="NE2"/></Mode><Mode Name="D2" UserName="Data"><Mode Name="D20" UserName="8 bits"/><Mode Name="D21" UserName="16 bits"/></Mode><Mode Name="W2" UserName="Wait"><Mode Name="W20" UserName="Asynchronous"/></Mode><Mode Name="L2" UserName="Lines"><Mode Name="L20" UserName="4 bits"/><Mode Name="L21" UserName="5 bits"/></Mode></Mode>
            <Mode Name="K3" UserName="Bank 3"><Mode Name="C3" UserName="Chip Select"><Mode Name="C30" UserName="NE1"/><Mode Name="C31" UserName="NE2"/></Mode><Mode Name="D3" UserName="Data"><Mode Name="D30" UserName="8 bits"/><Mode Name="D31" UserName="16 bits"/></Mode><Mode Name="W3" UserName="Wait"><Mode Name="W30" UserName="Asynchronous"/></Mode><Mode Name="L3" UserName="Lines"><Mode Name="L30" UserName="4 bits"/><Mode Name="L31" UserName="5 bits"/></Mode></Mode>
            <Mode Name="F1" UserName="FS"><Mode Name="F2" UserName="HID"><Mode Name="F3" UserName="MOUSE"><Mode Name="F3"/></Mode><Mode Name="F4" UserName="KEYBOARD"><Mode Name="F4"/></Mode></Mode></Mode>
            <Mode Name="H1" UserName="HS"><Mode Name="H2" UserName="HID"><Mode Name="H3" UserName="MOUSE"><Mode Name="H3"/></Mode><Mode Name="H4" UserName="KEYBOARD"><Mode Name="H4"/></Mode></Mode></Mode>"#,
        )))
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
    assert!(!w.no_refresh); // and may do so for the user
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

/// A window that somebody left open in front of the project is named; it is not ours to close.
#[test]
fn what_is_in_front_of_the_project_is_named() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { title: "STM32CubeMX a.ioc: STM32F429ZITx".into(), ..Fake::new() }, Session::default());
    w.dialogs.push_back(("New Project", "", &[]));
    let v = send(&mut w, &mut s, "SPI1: Mode=Transmit Only Master");
    assert!(v["not_done"].to_string().contains("not on screen: CubeMX shows 'New Project'") && w.pressed.is_empty(), "{v:#}");
}

/// The Home page has none of the tabs of the project that is open behind it, and LPBAM has two of its own.
#[test]
fn from_the_home_page_it_goes_back_to_the_open_project() {
    for tab in ["Home", "LPBAM"] {
        for (name, plan) in [("a.ioc", "clock source=PLL"), ("Untitled", "clock source=PLL"), ("Untitled", "SPI1: Mode=Transmit Only Master")] {
            let _own = own_folder();
            let (mut w, mut s) = (Fake { title: format!("STM32CubeMX {name}: STM32F429ZITx"), tab: tab.into(), ..Fake::new() }, Session::default());
            let v = send(&mut w, &mut s, plan);
            assert!(v["status"] == "applied" && w.starts == 1 && w.tab != "LPBAM", "{tab} {v:#}");
        }
        // the pink cross of a wrong value is on the tabs only, and here it goes when the clock is looked at
        let own = own_folder();
        let (mut w, mut s) = (Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), tab: tab.into(), red_clock: true, ..Fake::new() }, Session::default());
        let v = send(&mut w, &mut s, &format!("save {}", own.0.join("a/a.ioc").display()));
        assert!(v["status"] == "applied" && !w.red_clock, "{tab} {v:#}");
    }
}

#[test]
fn the_folder_of_the_last_project_does_not_matter() {
    let own = own_folder();
    let (mut w, mut s) = (Fake { tab: "Project Manager".into(), no_drive: true, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nsave {}", own.0.join("a/a.ioc").display()));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "16", "{v:#}");
    assert_eq!(w.pressed, ["Project Manager Settings: OK"]);
    // it is there already when the work starts
    let gone = ("Project Manager Settings", "The Project Location path is invalid. The Drive [P:] does not exist in your system", &["OK"][..]);
    w.dialogs.push_back(gone);
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "applied" && w.dialogs.is_empty() && w.pressed.last().is_some_and(|p| p == "Project Manager Settings: OK"), "{:?} {v:#}", w.pressed);
}

/// The question about a red clock hides the page: that is no clean page.
#[test]
fn a_clock_that_stays_red_is_named() {
    let own = own_folder();
    let (mut w, mut s) = (Fake { red_clock: true, red_for_good: true, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("clock source=PLL\nsave {}", own.0.join("a/a.ioc").display()));
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("out of range") && !v.to_string().contains("to save the project"), "{v:#}");
    assert!(!w.pressed.is_empty() && w.pressed.iter().all(|p| p == "Clock configuration: No"), "{:?}", w.pressed);
}

/// A page that is empty, or not there, says nothing about its values.
#[test]
fn a_page_that_is_not_there_is_not_clean() {
    let mut w = Fake { tab: "Clock Configuration".into(), red_clock: true, red_for_good: true, lost_track: true, ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(matches!(r.clock_issues(), Err(Stop::Fail(why)) if why.contains("not on screen")));
    let mut w = Fake { tab: "LPBAM".into(), red_clock: true, ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    r.stuck = 1e9;
    assert!(matches!(r.check_errors(), Err(Stop::Fail(why)) if why.contains("not on screen")));
}

/// When the way back does not work, that costs a few seconds, and not in each step again.
#[test]
fn a_way_back_that_does_nothing_is_tried_once() {
    let mut w = Fake { tab: "Stuck".into(), ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    let begun = r.w.now();
    assert!((0..9).all(|_| r.tab("Clock Configuration").is_ok_and(|found| !found)));
    assert!(r.w.now() - begun < 6.0);
}

/// A tab that a page does not have is no reason to press the way back: in the project it hides the project.
#[test]
fn a_missing_tab_does_not_hide_the_project() {
    let mut w = Fake::new();
    assert!(Runner::new(&mut w, Session::default()).tab("CH0").is_ok_and(|found| !found));
    assert_eq!(w.tab, "Pinout & Configuration");
}

/// The name of the project may still have the cursor, on a page that is hidden: a value typed there renames the project.
#[test]
fn nothing_is_typed_while_the_cursor_is_in_no_field_of_the_table() {
    let own = own_folder();
    let (mut w, mut s) = (Fake { lose: vec!["Data Size"; 12], ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}", own.0.join("a/a.ioc").display()));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "16", "{v:#}");
}

#[test]
fn a_setting_that_is_not_in_the_file_is_made_and_saved_again() {
    let own = own_folder();
    let chip = Chip { ips: vec![("SPI1".into(), "x".into())], ..Default::default() };
    let plan = |n: &str| format!("{PLAN}\nsave {}", own.0.join(format!("{n}/{n}.ioc")).display());
    let (mut w, mut s) = (Fake { chip: Some(chip), forgets: 1, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &plan("a"));
    assert!(v["status"] == "applied" && steps(&v).iter().any(|s| s.ends_with("(again)")), "{v:#}");
    // the names of the other peripheral are not known here
    assert_eq!(v["not_verified"], json!(["SPI1: Mode=Transmit Only Master", "ADC1: IN0=on"]));
    w.forgets = 2;
    let v = send(&mut w, &mut s, &plan("b"));
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("SPI1: Data Size is 8, ST's default, in the saved file, although the screen shows it"), "{v:#}");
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

/// CubeMX says why it does not take a value. There is only OK to press, so that is nothing to ask the user.
#[test]
fn a_value_that_cubemx_refuses_is_tried_again_after_the_clock() {
    let own = own_folder();
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake { refuses: Some("Data Size"), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\n{save}"));
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("does not take this value: It cannot be so. Please set Prescaler more than 6"), "{v:#}");
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nclock source=PLL\n{save}"));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "16" && w.pressed.iter().all(|p| p == "Parameter Error: OK" || p.starts_with("Save")), "{v:#} {:?}", w.pressed);
    let tries = |w: &Fake| w.pressed.iter().filter(|p| p.starts_with("Parameter")).count();
    // at its place and at the end of the first plan, and at its place in this one; it is about this value, so no rule for the next project
    assert!(tries(&w) == 3 && v["learned"].is_null(), "{v:#} {:?}", w.pressed);
    // a value that is wrong already is only a pink cross, and CubeMX complains about it before it takes another one
    (w.crossed, w.pressed) = (Some("Data Size"), vec![]);
    let v = send(&mut w, &mut s, "SPI1: Data Size=4");
    assert!(steps(&v) == ["applied: SPI1: Data Size=4"] && w.get("SPI1", "Data Size") == "4" && tries(&w) == 2, "{v:#} {:?}", w.pressed);
    // and when that is the value of the plan, it is not said to be fine
    (w.crossed, w.pressed) = (Some("Data Size"), vec![]);
    let v = send(&mut w, &mut s, "SPI1: Data Size=4");
    assert!(steps(&v) == ["already_set: SPI1: Data Size=4 (worked at the end)"] && tries(&w) == 2, "{v:#} {:?}", w.pressed);
    // one that the plan did not cause is not pressed away
    (w.dialogs, w.pressed) = ([("Parameter Error", "Please set Prescaler more than 6", &["OK"][..])].into(), vec![]);
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "needs_user_decision" && w.pressed.is_empty(), "{v:#}");
}

#[test]
fn an_unclear_name_is_for_the_ai_to_correct_each_time() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let v = send(&mut w, &mut s, &format!("{PLAN}\nADC1: Ratio=3\n{save}"));
    assert!(v["status"] == "not_applied" && v["not_done"].as_array().unwrap().len() == 1 && v["not_done"].to_string().contains("fits several rows"), "{v:#}");
    w.folded = vec!["B"];
    let v = send(&mut w, &mut s, &format!("ADC1: B > Ratio=3; Event Selection=Update\n{save}"));
    assert!(v["status"] == "applied" && w.get("ADC1", "B > Ratio") == "3" && w.get("ADC1", "A > Ratio") == "1", "{v:#}");
    assert_eq!([w.get("ADC1", "Event Selection TRGO"), w.get("ADC1", "Event Selection TRGO2")], ["Update", "Reset"]);
    // which of the two was meant holds for this project only, also when one of them is in a folded section
    w.folded = vec!["A"];
    let v = send(&mut w, &mut s, "ADC1: Ratio=5");
    assert!(v["status"] == "not_applied" && w.get("ADC1", "B > Ratio") == "3", "{v:#}");
}

#[test]
fn the_folded_row_of_a_rank_is_opened_also_from_another_tab() {
    let own = own_folder();
    let (mut w, mut s) = (Fake { ranks: 1, channel: "NVIC Settings".into(), ..Fake::new() }, Session::default());
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let v = send(&mut w, &mut s, &format!("{PLAN}\nADC1: Rank 1 > Sampling Time=480\n{save}"));
    assert!(v["status"] == "applied" && w.get("ADC1", "Rank 1 > Sampling Time") == "480", "{v:#}");
    w.unfolded = String::new();
    let v = send(&mut w, &mut s, "ADC1: Sampling Time=15"); // one rank, so it is clear which
    assert!(v["status"] == "applied" && w.get("ADC1", "Rank 1 > Sampling Time") == "15", "{v:#}");
    w.ranks = 2; // the first one is still open, but the second has the setting as well
    let v = send(&mut w, &mut s, "ADC1: Sampling Time=28");
    assert!(v["not_done"].to_string().contains("one for each of ['Rank 1', 'Rank 2']"), "{v:#}");
    let v = send(&mut w, &mut s, "ADC1: Rank 2 > Sampling Time=28");
    assert!(v["status"] == "applied" && [w.get("ADC1", "Rank 1 > Sampling Time"), w.get("ADC1", "Rank 2 > Sampling Time")] == ["15", "28"], "{v:#}");
    // most chips call an injected rank 'Rank' too
    (w.injected, w.unfolded) = (true, String::new());
    let v = send(&mut w, &mut s, "ADC1: Injected > Rank 1 > Sampling Time=84");
    assert!(v["status"] == "applied" && [w.get("ADC1", "Rank 1 > Sampling Time"), w.get("ADC1", "Injected > Rank 1 > Sampling Time")] == ["15", "84"], "{v:#}");
    // a click made CubeMX draw the table anew: the section is folded, and the first click on it only moves the rows
    (w.folded, w.unfolded) = (vec!["Injected"; 2], String::new());
    let v = send(&mut w, &mut s, "ADC1: Injected > Rank 1 > Sampling Time=15");
    assert!(v["status"] == "applied" && w.get("ADC1", "Injected > Rank 1 > Sampling Time") == "15", "{v:#}");
    let v = send(&mut w, &mut s, "ADC1: Rank 1 > Sampling Time=3");
    assert!(v["not_done"].to_string().contains("not one clear section"), "{v:#}");
    w.injected = false;
    let v = send(&mut w, &mut s, "ADC1: Rank 7 > Sampling Time=28");
    assert!(v["not_done"].to_string().contains("'A >', 'Ratio'"), "{v:#}");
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
    // the same for the clock, which is also wrong in the file: that must not make the save a failure
    w.set.insert("RCC.HCLKFreq_Value".into(), "16000000".into());
    (w.lost_track, w.page) = (true, "SYS".into());
    let v = send(&mut w, &mut s, &format!("clock source=PLL; hclk=160\n{save}"));
    assert!(steps(&v).contains(&"applied: open the saved project again") && w.set["hz"] == "160", "{v:#}");
    // no line after the first is tried on empty pages
    (w.lost_track, w.page) = (true, "SYS".into());
    let before = w.t;
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nADC1: IN0=off; Continuous Requests=on\n{save}"));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "16" && w.get("ADC1", "IN0") == "false" && w.t - before < 60.0, "{} {v:#}", w.t - before);
    // the right page is in front and has nothing in it: seen at the first line, not after three tries of each
    (w.lost_track, w.page) = (true, "SPI1".into());
    let before = w.t;
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=8\nSPI1: Mode=Full-Duplex Master\nADC1: IN0=on\n{save}"));
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "8" && w.t - before < 40.0, "{} {v:#}", w.t - before);
    // without a save line there is no way to a sound window
    (w.lost_track, w.page) = (true, "SYS".into());
    let v = send(&mut w, &mut s, "SPI1: Data Size=8\nADC1: IN0=on");
    assert!(v["error"].as_str().unwrap().contains("together with the save line"), "{v:#}");
}

#[test]
fn one_page_that_does_not_open_is_no_reason_to_start_again() {
    let own = own_folder();
    let (mut w, mut s) = (Fake { closed_page: "ADC1", ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}", own.0.join("a/a.ioc").display()));
    assert!(v["not_done"][0]["why"].as_str().unwrap().contains("no page for 'ADC1'") && !s.reopened && w.starts == 1 && w.get("SPI1", "Data Size") == "16", "{v:#}");
}

#[test]
fn pages_that_stay_empty_need_a_new_cubemx() {
    let own = own_folder();
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    (w.lost_track, w.lost_for_good, w.page) = (true, true, "SYS".into());
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=8\n{save}"));
    assert!(v["status"] == "applied" && w.starts == 2 && w.get("SPI1", "Data Size") == "8" && w.get("ADC1", "IN0") == "true", "{v:#}");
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
    let v = send(&mut w, &mut s, &plan.replace("a/a.ioc", "b/b.ioc"));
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
fn a_window_that_closes_while_it_is_read_is_no_question() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![("Generating Project...", "", &["Cancel"])];
    w.fleeting = Some((0.0, DONE_MESSAGE));
    std::fs::create_dir_all(own.0.join("a/Core/Src")).unwrap();
    std::fs::write(own.0.join("a/Core/Src/main.c"), "  hspi1.Init.DataSize = SPI_DATASIZE_4BIT;\n").unwrap();
    let v = send(&mut w, &mut s, &format!("{PLAN}\nADC1: Number Of Conversion=2\nsave {}\nbuild", own.0.join("a/a.ioc").display()));
    assert!(v["status"] == "applied" && w.pressed.last().unwrap() == "Code Generation: Close", "{v:#}");
    assert!(v["steps"].to_string().contains("Enable Regular Conversions=Enable (needed for Number Of Conversion)") && w.get("ADC1", "Number Of Conversion") == "2", "{v:#}");
    assert!(v["doubts"].as_array().unwrap().len() == 1 && v["doubts"][0].as_str().unwrap().starts_with("SPI1 sends 4 bits"), "{v:#}");
}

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
    w.dialogs.push_back(DONE_MESSAGE); // CubeMX goes on by itself after the answer
    w.after_generate = vec![SMPS];
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && v["build"]["ok"] == true && w.after_generate.len() == 1, "the button must not be pressed again: {v:#}");
    assert!(std::fs::read_to_string(own.0.join("work/a/.stm32cubemx_decisions.json")).unwrap().contains("\"relayed\""));

    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![SMPS];
    let v = send(&mut w, &mut s, &format!("practice on\n{PLAN}\nsave {}\ngenerate", file("practice")));
    // SMPS was chosen by the AI and the code asked for again; this small CubeMX then gives no second answer
    assert!(w.get("PWR", "Power Regulator") == "SMPS" && w.pressed.contains(&"Warning: Power: No".into()) && v["not_done"].to_string().contains("was not generated"), "{v:#}");
    let log = std::fs::read_to_string(own.0.join("practice/a/.stm32cubemx_decisions.json")).unwrap();
    assert!(log.contains("ai_practice") && !log.contains("relayed"));

    // refused outside a practice folder, and `run continue` does not do the lines of that plan all the same
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, &format!("practice on\nnew STM32F429ZIT6\nTSC: Width=24 bits\nsave {}", file("work2")));
    assert!(v["error"].to_string().contains("only works for a project saved inside"), "{v:#}");
    send(&mut w, &mut s, "continue");
    assert_eq!((w.get("TSC", "Width").as_str(), w.title.as_str()), ("Disable", "STM32CubeMX Untitled"));
}

#[test]
fn a_long_download_hands_back_and_its_licence_is_a_question_for_the_user() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![("Downloading selected software packages", "Download File stm32cube_fw_f4_v1280.zip", &["Cancel"])];
    let v = send(&mut w, &mut s, &format!("practice on\n{PLAN}\nsave {}\nbuild", own.0.join("practice/a/a.ioc").display()));
    assert!(v["status"] == "not_finished" && v["next"].to_string().contains("continue. It does: generate | build"), "{v:#}");
    for (answer, button) in [("I do not accept", "Cancel"), ("I agree", "Finish")] {
        w.dialogs = [("Licensing Agreement", "Please read and accept", &["I agree", "I do not accept", "Finish", "Cancel"][..])].into();
        let v = send(&mut w, &mut s, "continue");
        assert!(v["status"] == "needs_user_decision" && v["choices"] == json!(["I agree", "I do not accept", "Cancel"]), "{v:#}");
        assert!(session::check_answer(&s, answer, "", "").is_err(), "a licence is never a practice choice");
        let ask = s.pending.clone().unwrap();
        let mut r = Runner::new(&mut w, std::mem::take(&mut s));
        assert!(r.answered(&ask, answer, "relayed", "my words").is_ok());
        s = r.s;
        assert_eq!(w.pressed.last().unwrap(), &format!("Licensing Agreement: {button}"));
        let log = std::fs::read_to_string(own.0.join("practice/a/.stm32cubemx_decisions.json")).unwrap();
        assert!(log.contains("dialog::Licensing Agreement") && log.contains(&format!("\"{answer}\"")) && log.contains("my words"), "{log}");
    }
    w.dialogs.push_back(DONE_MESSAGE);
    w.after_generate = vec![SMPS];
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && v["build"]["ok"] == true && w.after_generate.len() == 1, "{v:#}");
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
fn on_a_small_screen_the_parameters_get_room_for_their_help_box() {
    for (height, before, after) in [(1080, 638, 638), (860, 532, 460), (728, 467, 330)] {
        let mut w = Fake { page: "SPI1".into(), divider: before, ..Fake::new() };
        let mut r = Runner::new(&mut w, Session::default());
        r.main.rect = Rect { x: 0, y: 0, width: 1366, height };
        for _ in 0..2 {
            assert!(r.share_room().is_ok()); // the second time it stays where it is
            assert_eq!(r.w.divider, after, "{height}");
        }
    }
}

#[test]
fn pink_is_the_error_colour_only() {
    let img = |c: [u8; 3]| Picture { ox: 0, oy: 0, w: 10, h: 10, rgb: c.repeat(100) };
    let sees = |c| pink(&img(c), Rect::default(), [0, 0, 10, 10]);
    assert!(sees([255, 0, 128]) && !sees([255, 255, 255]) && !sees([255, 246, 204]) && !sees([255, 0, 0]));
}

#[test]
fn pins_are_found_on_a_package_with_four_sides_only() {
    let chip = |package: &str| Chip { package: package.into(), ..Default::default() };
    let at = |p: &str| pin_place(&chip("LQFP48"), p, [0.0, 0.0, 155.0, 155.0]).ok().unwrap();
    assert!(at("1").cx() < 10 && at("13").cy() > 145 && at("25").cx() > 145 && at("37").cy() < 10); // a pin on each side, against the clock
    assert!(at("1").right() < 18 && at("1").bottom() < at("2").y && at("13").right() < at("14").x); // and none reaches into the next
    assert!(pin_place(&chip("LGA77"), "1", [0.0; 4]).is_err());
}

#[test]
fn balls_and_the_legs_of_small_chips_are_found_too() {
    let pins = |all: &[&str]| all.iter().map(|p| (String::new(), p.to_string(), vec![])).collect::<Vec<_>>();
    // the balls of a TFBGA240 as CubeMX draws them: rows A to U without I, O, Q and S
    let h747 = Chip { package: "TFBGA240".into(), pins: pins(&["A1", "A17", "B2", "C1", "D1", "E1", "F1", "G1", "H1", "J1", "K1", "L1", "M1", "N1", "P1", "R1", "T1", "U1"]), ..Default::default() };
    let at = |p: &str| pin_place(&h747, p, [810.0, 241.0, 1532.0, 963.0]).ok().unwrap();
    for (place, x, y) in [("A1", 834, 266), ("A17", 1506, 266), ("U1", 834, 938), ("K17", 1506, 644)] {
        assert!((at(place).cx() - x).abs() < 4 && (at(place).cy() - y).abs() < 4, "{place}: {:?}", at(place));
    }
    let so8 = |p: &str| pin_place(&Chip { package: "SO8N".into(), ..Default::default() }, p, [1038.0, 528.0, 1285.0, 705.0]).ok().unwrap();
    assert!(so8("1").cx() < 1060 && so8("1").cy() < 560 && so8("4").cy() > 680 && so8("5").cx() > 1260 && so8("5").cy() > 680 && so8("8").cy() < 560);
    assert!(in_use([98, 196, 139]) && in_use([0, 204, 68]) && in_use([255, 211, 0]) && in_use([114, 153, 129]));
    assert!(!in_use([185, 196, 202]) && !in_use([255, 246, 204]) && !in_use([142, 141, 126]) && !in_use([156, 164, 171]));
}

#[test]
fn a_list_is_found_by_what_is_new_in_the_picture() {
    let paint = |from: i32, to: i32| Picture { ox: 0, oy: 0, w: 200, h: 50, rgb: (0..50).flat_map(|y| (0..200).flat_map(move |x| if y >= 20 && (from..to).contains(&x) { [200, 210, 220] } else { [255, 255, 255] })).collect() };
    let (before, now) = (paint(0, 0), paint(30, 130));
    assert_eq!(new_row(&before, &now, [10, 5, 200, 50], 96), Some((30, 130, 20)));
    assert_eq!(new_row(&before, &paint(30, 60), [10, 5, 200, 50], 96), None);
    assert_eq!(new_row(&before, &paint(0, 60), [10, 5, 200, 50], 24), Some((10, 60, 20))); // half of it is behind the edge
}

/// Two pins of a chip that has a GPDMA.
fn small_chip() -> Chip {
    let pin = |name: &str, can: &[&str]| (name.to_string(), "1".to_string(), can.iter().map(|c| c.to_string()).collect());
    Chip { package: "LQFP144".into(), pins: vec![pin("PB1", &["Reset_State", "SPI1_SCK", "TIM1_CH1N"]), pin("PB3 (JTDO)", &["TIM1_CH1", "GPIO_Output"]), pin("PC2_C", &["GPIO_Analog"])], gpdma: true, ..Default::default() }
}

#[test]
fn an_impossible_pin_is_refused_before_the_first_click() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { chip: Some(small_chip()), ..Fake::new() }, Session::default());
    let plan = "new STM32F429ZIT6\npin PB12=output; label=CS\npin PB1=TIM1_CH1\npin PB3=output\npin PC2=analog\nSPI1: Data Size=16";
    let v = send(&mut w, &mut s, plan);
    assert!(v["status"] == "not_applied" && w.acts == 0 && s.rest.is_none() && v["next"].as_str().unwrap().starts_with("Nothing was clicked"), "{v:#}");
    let why: Vec<&str> = v["not_done"].as_array().unwrap().iter().filter_map(|n| n["why"].as_str()).collect();
    assert!(why.len() == 2 && why[0].contains("no pin PB12") && why[0].contains("'PB1', 'PB3'") && why[1].contains("TIM1_CH1 is on PB3"), "{why:?}");
    // the same plan again is the AI's own decision
    let v = send(&mut w, &mut s, plan);
    assert!(w.acts > 0 && w.get("SPI1", "Data Size") == "16" && v["next"].as_str().unwrap().starts_with("Everything else"), "{v:#}");
    let v = send(&mut w, &mut s, "pin PB1=SPI1_SCK\npin PB12=output");
    assert!(v["not_done"].as_array().unwrap().len() == 1, "{v:#}");
}

/// CubeMX takes the mode of channel 1 only after the one of channel 2. Before that 'Polarity' fits channel 2 alone, and
/// the value went there without a word.
#[test]
fn a_value_waits_for_every_mode_of_its_line() {
    let _own = own_folder();
    let chip = Chip { ips: vec![("TIM2".into(), "x".into())], ..small_chip() };
    let (mut w, mut s) = (Fake { chip: Some(chip.clone()), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\nTIM2: Channel1=Indirect; Channel2=Direct; Polarity=Falling");
    let left = v["not_done"].as_array().unwrap();
    assert!(left.len() == 1 && left[0]["why"].as_str().unwrap().contains("fits several rows"), "{v:#}");
    assert_eq!([w.get("TIM2", "One > Polarity"), w.get("TIM2", "Two > Polarity"), w.get("TIM2", "Channel1")], ["Rising", "Rising", "Indirect"]);
    let v = send(&mut w, &mut s, "TIM2: One > Polarity=Falling");
    assert!(v["status"] == "applied" && w.get("TIM2", "One > Polarity") == "Falling" && w.get("TIM2", "Two > Polarity") == "Rising", "{v:#}");
}

/// The file has no line for a default, so it cannot tell that a later line has reset a value.
#[test]
fn a_value_that_a_later_line_resets_is_set_again() {
    let own = own_folder();
    let file = own.0.join("demo/demo.ioc").display().to_string();
    let chip = Chip { ips: vec![("TSC".into(), "x".into())], ..small_chip() };
    let (mut w, mut s) = (Fake { chip: Some(chip), resets: Some(("Width", "Timing Time (ns)")), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &format!("new STM32F429ZIT6\nTSC: Timing Time (ns)=7\nTSC: Width=8 bits\nsave {file}"));
    assert!(v["status"] == "applied" && w.get("TSC", "Timing Time (ns)") == "7" && w.title.contains("demo.ioc:"), "{v:#}");
    assert!(steps(&v).contains(&"applied: TSC: Timing Time (ns)=7 (again, a later line had reset it)"), "{v:#}");
    // nothing is touched when all is still in place
    w.resets = None;
    let before = w.acts;
    let v = send(&mut w, &mut s, &format!("TSC: Timing Time (ns)=7\nsave {file}"));
    assert!(v["status"] == "applied" && w.acts - before < 12 && !steps(&v).iter().any(|s| s.contains("again")), "{} {v:#}", w.acts - before);
}

#[test]
fn a_question_is_shown_without_html() {
    let shown = "<html>\n  <head>\n    <style>a { }</style>\n  </head>\n  <body>\n    &#160; - ICACHE must be on &amp; ready.<br>Do you still want to generate code ? </b>\n  </body>\n</html>";
    assert_eq!(plain(shown), "- ICACHE must be on & ready. Do you still want to generate code ?");
    assert_eq!(plain("The value  a < b"), "The value  a < b");
}

/// CubeMX puts the signals of a mode on their pins by itself. Where only one pin is possible a look is enough.
#[test]
fn a_mode_places_the_signals_that_have_one_pin() {
    let step = |line: &str| parse_plan(line).unwrap().remove(0);
    let mut chip = small_chip();
    assert!(one_place(&chip, &step("pin PB1=SPI1_SCK")) && !one_place(&chip, &step("pin PB3=SPI1_SCK")));
    let _own = own_folder();
    let (mut w, mut s) = (Fake { chip: Some(chip.clone()), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\npin PB1=SPI1_SCK\nSPI1: Mode=Full-Duplex Master");
    let did: Vec<&str> = steps(&v).into_iter().filter(|s| s.contains("SPI1")).collect();
    assert!(v["status"] == "applied" && did == ["applied: SPI1: Mode=Full-Duplex Master", "applied: pin PB1=SPI1_SCK"], "{v:#}");
    let v = send(&mut w, &mut s, "pin PB1=SPI1_SCK\nSPI1: Mode=Full-Duplex Master");
    assert!(steps(&v) == ["already_set: SPI1: Mode=Full-Duplex Master", "already_set: pin PB1=SPI1_SCK"], "{v:#}");
    // another value of the peripheral puts no signal on a pin; its mode does, however the plan spells its name
    let v = send(&mut w, &mut s, "pin PB1=SPI1_SCK\nSPI1: Mode=Full-Duplex Master; Data Size=16 Bits");
    assert!(steps(&v).ends_with(&["applied: SPI1: Data Size=16 Bits", "already_set: pin PB1=SPI1_SCK"]), "{v:#}");
    let (mut w, mut s) = (Fake { chip: Some(chip.clone()), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\npin PB1=SPI1_SCK\nspi1: Mode=Full-Duplex Master");
    assert!(steps(&v).ends_with(&["applied: spi1: Mode=Full-Duplex Master", "applied: pin PB1=SPI1_SCK"]), "{v:#}");
    // the same when the plan is cut in two after the mode
    let (mut w, mut s) = (Fake { chip: Some(chip.clone()), ..Fake::new() }, Session::default());
    let mut cuts = 0;
    let mut plan = "new STM32F429ZIT6\npin PB1=SPI1_SCK\nSPI1: Mode=Full-Duplex Master";
    let last = loop {
        let mut r = Runner::new(&mut w, std::mem::take(&mut s));
        let done = r.run(plan, 0.01);
        let v = r.answer(done, 1.0);
        s = r.s;
        if v["status"] != "not_finished" {
            break v;
        }
        (cuts, plan) = (cuts + 1, "continue");
        assert!(cuts < 9, "{v:#}");
    };
    assert!(cuts > 1 && steps(&last).ends_with(&["applied: pin PB1=SPI1_SCK"]), "{cuts} {last:#}");
    // without the mode in the plan, or with a second pin that can have it, the pin comes first as before
    chip.pins[1].2.push("SPI1_SCK".into());
    assert!(!one_place(&chip, &step("pin PB1=SPI1_SCK")));
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\npin PB1=SPI1_SCK");
    assert!(v["status"] == "not_applied", "{v:#}"); // this CubeMX has no picture of the chip to click on
}

/// The field 'Request' on the tab 'All Channels' is only a caption: a project that has it filled in compiles, and its
/// DMA does nothing.
#[test]
fn a_dma_request_gets_a_channel_of_its_own_on_a_chip_with_gpdma() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { chip: Some(small_chip()), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\ndma USART2_RX; Mode=Circular\ndma USART2_TX");
    let left: Vec<&str> = v["not_done"].as_array().unwrap().iter().filter_map(|n| n["step"].as_str()).collect();
    assert_eq!(left, ["irq GPDMA1 Channel 0 global interrupt", "irq GPDMA1 Channel 1 global interrupt"], "{v:#}"); // there is no NVIC here
    let get = |w: &Fake, key: &str| w.get("GPDMA1", key);
    assert_eq!([get(&w, "CH0 > Request"), get(&w, "CH1 > Request"), get(&w, "All Channels > Request")], ["USART2_RX", "USART2_TX", ""]);
    assert_eq!([get(&w, "CH0 > Circular Mode"), get(&w, "CH0 > Destination Address Increment After Transfer")], ["Enable", "Enabled"]);
    assert_eq!([get(&w, "CH1 > Direction"), get(&w, "CH1 > Source Address Increment After Transfer")], ["Memory To Peripheral", "Enabled"]);
    assert_eq!(get(&w, "Channel 10 - 2 Words Internal FIFO"), "Disable");
    // sent again it finds its channels
    send(&mut w, &mut s, "dma USART2_TX\ndma USART2_RX");
    assert_eq!([get(&w, "CH0 > Request"), get(&w, "CH1 > Request")], ["USART2_RX", "USART2_TX"]);
    // a line that does not say which channel is not guessed, and the caption is never filled in
    w.channel = "All Channels".into();
    let v = send(&mut w, &mut s, "GPDMA1: Request=ADC1");
    assert!(v["not_done"][0]["why"].as_str().unwrap().contains("Write 'CH1 > Request=...'") && get(&w, "All Channels > Request").is_empty(), "{v:#}");
    let v = send(&mut w, &mut s, "GPDMA1: CH1 > Request=ADC1");
    assert!(v["status"] == "applied" && get(&w, "CH1 > Request") == "ADC1", "{v:#}");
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

#[test]
fn the_rest_of_a_plan_never_lands_in_a_project_that_the_user_has_opened() {
    let own = own_folder();
    let mine = own.0.join("mine/mine.ioc").to_string_lossy().replace('\\', "/");
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.file = mine.clone();
    w.save();
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    s.all = parse_plan("SPI1: Data Size=8").unwrap();
    s.rest = Some((s.all.clone(), String::new())); // stopped here
    w.load(&mine);
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.file.ends_with("a/a.ioc") && w.get("SPI1", "Data Size") == "8", "{v:#}");
    assert!(w.disk[&mine].is_empty());
    w.load(&mine);
    let v = send(&mut w, &mut s, "SPI1: Data Size=4"); // a new plan is meant for what is open, and it is not ours
    assert!(v["status"] == "applied" && !s.ours && s.ioc == mine && w.file == mine, "{v:#}");
}

/// How many copies are beside a project.
fn copies(file: &str) -> usize {
    std::fs::read_dir(Path::new(file).parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("backup")).count()
}

#[test]
fn every_state_that_the_user_made_gets_a_copy_and_ours_does_not() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let file = mine(&mut w, &own.0, "prod/a/a.ioc");
    for size in [5, 6] {
        send(&mut w, &mut s, &format!("SPI1: Data Size={size}\nsave {file}"));
        assert_eq!(copies(&file), 1);
    }
    for (_, stamp) in &mut s.safe {
        *stamp -= 1; // the user has saved it by hand since
    }
    send(&mut w, &mut s, "SPI1: Data Size=7");
    assert_eq!(copies(&file), 2); // within one second
}

/// The user's own project, with its file on the disk.
fn mine(w: &mut Fake, own: &Path, name: &str) -> String {
    let file = own.join(name).to_string_lossy().replace('\\', "/");
    (w.file, w.set) = (file.clone(), BTreeMap::from([("SPI1.Data Size".to_string(), "4".to_string())]));
    w.save();
    file
}

/// `n` steps are left when a command ends.
fn stop_before(s: &mut Session, plan: &str) {
    s.all = parse_plan(plan).unwrap();
    for x in &mut s.all {
        x.id = s.ids + 1;
        s.ids += 1;
    }
    s.rest = Some((s.all.clone(), String::new()));
}

#[test]
fn a_save_under_another_name_does_not_touch_the_open_project() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let file = mine(&mut w, &own.0, "prod/motor/motor.ioc");
    w.set.insert("SPI1.Data Size".into(), "5".into()); // changed, not saved
    for to in ["demo/demo.ioc", "other/motor/motor.ioc"] {
        let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nsave {}\nbuild", own.0.join(to).display()));
        assert!(v["error"].to_string().contains("Nothing was changed") && v["build"].is_null() && w.get("SPI1", "Data Size") == "5" && w.disk[&file]["SPI1.Data Size"] == "4" && w.disk.len() == 1, "{to}: {v:#}");
        assert!(w.pressed.is_empty() && s.rest.is_none());
    }
    let v = send(&mut w, &mut s, &format!("save {file}"));
    assert!(v["status"] == "applied" && w.disk[&file]["SPI1.Data Size"] == "5", "{v:#}");
}

#[test]
fn a_new_project_never_takes_the_place_of_one_that_is_there() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let file = mine(&mut w, &own.0, "prod/motor/motor.ioc");
    let plan = |chip: &str, size: u32| format!("new {chip}\nSPI1: Data Size={size}\nsave {file}");
    // open or not, and with the same chip or another one
    for (open, chip) in [(true, "STM32F429ZIT6"), (false, "STM32F429ZIT6"), (true, "STM32F446RET6")] {
        if !open {
            w = Fake { disk: w.disk, ..Fake::new() };
        }
        let v = send(&mut w, &mut s, &plan(chip, 16));
        assert!(v["error"].to_string().contains("already exists") && w.disk[&file]["SPI1.Data Size"] == "4" && w.acts < 9, "{v:#}");
        w.load(&file);
    }
    // the plan that made it can be sent again
    let ours = plan("STM32F429ZIT6", 16).replace("motor", "ours");
    w = Fake { disk: w.disk, ..Fake::new() };
    for _ in 0..2 {
        let v = send(&mut w, &mut s, &ours);
        assert!(["applied", "already_set"].contains(&v["status"].as_str().unwrap()), "{v:#}");
    }
}

#[test]
fn a_file_with_the_same_name_in_another_folder_is_not_ours() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let theirs = mine(&mut w, &own.0, "prod/a/a.ioc");
    let ours = theirs.replace("prod", "test");
    let plan = |file: &str| format!("new STM32F429ZIT6\nSPI1: Data Size=16\nsave {file}");
    assert_eq!(send(&mut w, &mut s, &plan(&ours))["status"], "applied");
    w.load(&theirs); // the title stays the same
    let v = send(&mut w, &mut s, &plan(&theirs));
    assert!(v["error"].to_string().contains("already exists") && w.disk[&theirs]["SPI1.Data Size"] == "4", "{v:#}");
    // nobody has touched ours since we wrote it; what the user has saved in it gets a copy
    let v = send(&mut w, &mut s, &format!("open {ours}\nSPI1: Data Size=16"));
    assert!(v["status"] == "applied" && copies(&ours) == 0, "{v:#}");
    w.load(&ours);
    s = Session::default();
    w = Fake { disk: w.disk, ..Fake::new() };
    let again = plan(&ours.replace("/test/", "/third/"));
    let v = send(&mut w, &mut s, &again);
    assert_eq!(v["status"], "applied", "{v:#}");
    w.set.insert("SPI1.Data Size".into(), "7".into());
    w.t += 5.0;
    w.save();
    let v = send(&mut w, &mut s, &again);
    assert!(v["status"] == "applied" && w.get("SPI1", "Data Size") == "16" && copies(&ours.replace("/test/", "/third/")) == 1, "{v:#}");
}

#[test]
fn a_plan_that_goes_on_finds_its_project_among_two_with_the_same_name() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let theirs = mine(&mut w, &own.0, "prod/a/a.ioc");
    let ours = mine(&mut w, &own.0, "test/a/a.ioc");
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    let done = r.run(&format!("SPI1: Data Size=16\nsave {ours}"), 0.01);
    assert_eq!(r.answer(done, 1.0)["status"], "not_finished");
    s = r.s;
    w.load(&theirs);
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.disk[&ours]["SPI1.Data Size"] == "16" && w.disk[&theirs]["SPI1.Data Size"] == "4", "{v:#}");
}

#[test]
fn a_project_of_another_kind_is_not_taken_for_the_new_one() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let file = own.0.join("a/a.ioc").to_string_lossy().replace('\\', "/");
    let plan = |new: &str| format!("new {new}\nSPI1: Data Size=16\nsave {file}\nbuild");
    w.after_generate = vec![DONE_MESSAGE];
    send(&mut w, &mut s, &plan("STM32F429ZIT6; trustzone=off"));
    w.set.insert("Mcu.ContextProject".into(), "TrustZoneDisabled".into());
    w.save();
    let v = send(&mut w, &mut s, &plan("STM32F429ZIT6; trustzone=on"));
    assert!(v["not_done"][0]["why"].to_string().contains("TrustZoneDisabled") && v["build"].is_null(), "{v:#}");
    // the title does not show the whole part number, but the file has it
    let v = send(&mut w, &mut s, &plan("STM32F429ZIT6E").replace("a/a.ioc", "b/b.ioc"));
    assert!(v["not_done"].to_string().contains("the chip is STM32F429ZIT6 in") && v["build"].is_null() && steps(&v).contains(&"skipped: generate"), "{v:#}");
}

#[test]
fn a_plan_that_goes_on_is_judged_like_one_that_was_never_cut() {
    for cut in [false, true] {
        let own = own_folder();
        let chip = Chip { ips: vec![("SPI1".into(), "x".into())], ..Default::default() };
        let (mut w, mut s) = (Fake { chip: Some(chip), ..Fake::new() }, Session::default());
        let file = mine(&mut w, &own.0, "prod/motor/motor.ioc");
        w.forgets = 1; // the first save leaves the line out
        let mut r = Runner::new(&mut w, std::mem::take(&mut s));
        let done = r.run(&format!("SPI1: Data Size=16\nsave {file}"), if cut { 0.01 } else { 600.0 });
        let mut v = r.answer(done, 1.0);
        s = r.s;
        if cut {
            assert_eq!(v["status"], "not_finished");
            v = send(&mut w, &mut s, "continue");
        }
        assert!(v["status"] == "applied" && w.disk[&file]["SPI1.Data Size"] == "16", "{cut}: {v:#}");
    }
    // the command is ended from outside while it compiles
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![DONE_MESSAGE];
    let v = send(&mut w, &mut s, &format!("{PLAN}\nADC1: Ratio=3\nsave {}\nbuild", own.0.join("a/a.ioc").display()));
    let mut s = Session::load();
    assert!(v["status"] == "not_applied" && s.rest.as_ref().is_some_and(|(r, _)| r.len() == 1 && r[0].kind == "build"));
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("fits several rows"), "{v:#}");
}

#[test]
fn two_projects_with_the_same_file_name_are_not_mixed_up() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let theirs = mine(&mut w, &own.0, "prod/a/a.ioc");
    let ours = own.0.join("practice/a/a.ioc").to_string_lossy().replace('\\', "/");
    w = Fake { disk: w.disk, ..Fake::new() };
    send(&mut w, &mut s, &format!("practice on\n{PLAN}\nsave {ours}"));
    assert!(s.practice && s.ours && s.ioc == ours);
    // a plan on its way goes back to its own project
    stop_before(&mut s, "SPI1: Data Size=8");
    w.load(&theirs);
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.file == ours && w.get("SPI1", "Data Size") == "8", "{v:#}");
    // a new plan is for the open one, which gets its copy and no practice answers
    w.load(&theirs);
    w.after_generate = vec![("Clock Wizard", "Something to solve", &["Cancel", "OK"])];
    let v = send(&mut w, &mut s, "SPI1: Data Size=16\ngenerate");
    assert_eq!((&w.file, s.ours, &s.ioc, copies(&theirs)), (&theirs, false, &theirs, 1), "{v:#}");
    assert!(v["status"] == "needs_user_decision" && session::check_answer(&s, "Cancel", "", "").is_err(), "{v:#}");
}

#[test]
fn without_a_copy_nothing_is_changed() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let long = "x".repeat(235); // the name of the copy gets too long for the disk
    let file = own.0.join(format!("{long}.ioc"));
    if std::fs::write(&file, "Mcu.Family=STM32F4\n").is_err() {
        return; // this disk does not take such a name at all
    }
    w.load(&file.to_string_lossy());
    let v = send(&mut w, &mut s, "SPI1: Data Size=16");
    assert!(v["error"].as_str().unwrap().contains("nothing was changed") && w.get("SPI1", "Data Size") == "8", "{v:#}");
}

#[test]
fn a_hanging_cubemx_that_the_user_has_worked_in_is_not_ended_without_asking() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let save = format!("save {}", own.0.join("a/a.ioc").display());
    send(&mut w, &mut s, &format!("{PLAN}\n{save}"));
    (w.health, w.touched) = (Some(Health::Stuck), true);
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "needs_user_decision" && w.starts == 1, "{v:#}");
    s.pending = None;
    w.touched = false;
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "applied" && w.starts == 2 && w.get("SPI1", "Data Size") == "8", "{v:#}");
}

#[test]
fn a_window_that_cannot_be_read_does_not_hold_the_command_for_ever() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    (w.unreadable, w.touched) = (true, true);
    let v = send(&mut w, &mut s, "SPI1: Data Size=8");
    assert!(v["status"] == "needs_user_decision" && w.t < 2.0 * PATIENCE, "{v:#}");
}

#[test]
fn a_crash_while_the_next_project_is_made_brings_nothing_of_the_last_one() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nPWR: Power Regulator=SMPS"); // not saved
    w.crash_at = vec![w.acts + 2];
    let v = send(&mut w, &mut s, &format!("new STM32F446RET6\nSPI1: Data Size=16\nsave {}", own.0.join("b/b.ioc").display()));
    assert!(w.starts == 2 && !steps(&v).iter().any(|s| s.contains("Power Regulator")), "{v:#}");
}

#[test]
fn unsaved_lines_survive_two_crashes() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nPWR: Power Regulator=SMPS");
    w.crash_at = vec![w.acts + 1, w.acts + 9];
    let v = send(&mut w, &mut s, &format!("SPI1: Data Size=16\nsave {}", own.0.join("b/b.ioc").display()));
    assert!(v["status"] == "applied" && w.starts == 3 && w.get("PWR", "Power Regulator") == "SMPS" && w.get("SPI1", "Data Size") == "16", "{v:#}");
}

#[test]
fn what_failed_is_still_said_after_continue() {
    let own = own_folder();
    let plan = format!("{PLAN}\nADC1: Ratio=3\nsave {}\nbuild", own.0.join("a/a.ioc").display());
    // the time is up just after the line that fails
    let cut = |tenths: i32| {
        let mut w = Fake::new();
        let mut r = Runner::new(&mut w, Session::default());
        let done = r.run(&plan, tenths as f64 / 10.0);
        let v = r.answer(done, 1.0);
        let s = r.s;
        (v["next"].to_string().contains("run continue") && v["not_done"].to_string().contains("Ratio")).then_some((w, s))
    };
    let (mut w, mut s) = (5..300).find_map(cut).unwrap();
    w.after_generate = vec![DONE_MESSAGE];
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "not_applied" && v["not_done"].as_array().unwrap().len() == 1 && v["build"].is_null() && v["next"].to_string().contains("no code was made"), "{v:#}");
}

#[test]
fn old_code_is_never_compiled_after_a_failed_generation() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let wrong = ("Warning", "These peripherals still have some not configured or wrong parameter values:<br>[Clock, RCC] Do you still want to generate code ?", &["Yes", "No"][..]);
    w.after_generate = vec![(wrong.0, wrong.1, &["Yes", "No"])];
    send(&mut w, &mut s, &format!("{PLAN}\nsave {}\ngenerate", own.0.join("a/a.ioc").display()));
    s.rest = Some((vec![Step { kind: "build".into(), line: "build".into(), ..Default::default() }], String::new())); // the time was up here
    let v = send(&mut w, &mut s, "continue");
    assert!(v["not_done"].to_string().contains("Not compiled") && v.get("build").is_none(), "{v:#}");
}

#[test]
fn code_without_a_save_line_waits_for_what_works_at_the_end() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let file = mine(&mut w, &own.0, "a/a.ioc");
    w.after_generate = vec![DONE_MESSAGE];
    let v = send(&mut w, &mut s, &format!("open {file}\nADC1: Continuous Requests=Enabled\nSPI1: Mode=Transmit Only Master\ngenerate"));
    assert!(v["status"] == "applied" && steps(&v).contains(&"applied: generate") && w.get("ADC1", "Continuous Requests") == "Enabled", "{v:#}");
}

#[test]
fn a_question_about_the_code_is_asked_once() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let missing: Dialog = ("Firmware", "The firmware package is missing. Download it now?", &["Yes", "No"]);
    w.after_generate = vec![missing];
    let v = send(&mut w, &mut s, &format!("{PLAN}\nsave {}\nbuild", own.0.join("a/a.ioc").display()));
    assert_eq!(v["status"], "needs_user_decision", "{v:#}");
    let ask = s.pending.clone().unwrap();
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(r.answered(&ask, "No", "relayed", "no").is_ok());
    let mut s = r.s;
    w.after_generate = vec![missing];
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("after the answer") && v["not_done"].to_string().contains("Not compiled"), "{v:#}");
}

#[test]
fn an_answer_is_only_for_the_question_that_the_user_saw() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.after_generate = vec![SMPS];
    send(&mut w, &mut s, &format!("{PLAN}\nsave {}\ngenerate", own.0.join("a/a.ioc").display()));
    let ask = s.pending.clone().unwrap();
    w.dialogs = VecDeque::from([("Warning: Power", "All pins will be reset. Do you want to continue?", &["Yes", "No"][..])].map(|(t, x, _)| -> Dialog { (t, x, &["Yes", "No"]) }));
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(matches!(r.answered(&ask, "Yes", "relayed", "yes"), Err(Stop::Ask)) && r.s.pending.as_ref().unwrap().evidence.contains("reset"));
    assert!(!w.pressed.iter().any(|p| p.ends_with(": Yes")));
}

#[test]
fn an_answer_does_not_count_for_the_same_question_that_comes_later() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let mut ids = vec![];
    for name in ["a", "b", "b"] {
        w.after_generate = vec![SMPS];
        send(&mut w, &mut s, &format!("{PLAN}\nsave {}\ngenerate", own.0.join(format!("{name}/{name}.ioc")).display()));
        let ask = s.pending.clone().unwrap();
        send(&mut w, &mut s, "continue"); // it is still the same question
        assert_eq!(s.pending.as_ref().unwrap().id(), ask.id());
        ids.push(ask.id());
        if ids.len() < 3 {
            let mut r = Runner::new(&mut w, std::mem::take(&mut s));
            assert!(r.answered(&ask, "No", "relayed", "no").is_ok());
            s = r.s;
        }
    }
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && session::check_answer(&s, "Yes", "yes", &ids[1]).unwrap_err().contains("another question"));
}

#[test]
fn opening_goes_on_after_the_question_about_the_old_project() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let next = mine(&mut w, &own.0, "next/next.ioc");
    mine(&mut w, &own.0, "old/old.ioc");
    w.ask_to_save = Some(("Question", "old.ioc has been modified. Would you like to save it?", &["Yes", "No"]));
    let v = send(&mut w, &mut s, &format!("open {next}\nSPI1: Data Size=8"));
    assert_eq!(v["status"], "needs_user_decision", "{v:#}");
    let ask = s.pending.clone().unwrap();
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(r.answered(&ask, "No", "relayed", "no").is_ok());
    let mut s = r.s;
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && w.file == next && w.get("SPI1", "Data Size") == "8" && w.dialogs.is_empty(), "{v:#}");
}

#[test]
fn practice_answers_nothing_about_a_project_of_the_user() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let theirs = mine(&mut w, &own.0, "work/myboard/myboard.ioc");
    w.ask_to_save = Some(("Question", "myboard.ioc has been modified would you like to save it?", &["Yes", "No"]));
    let ours = mine(&mut w, &own.0, "practice/x/x.ioc");
    w.load(&theirs);
    let v = send(&mut w, &mut s, &format!("practice on\nopen {ours}\nsave {ours}"));
    assert!(v["status"] == "needs_user_decision" && session::check_answer(&s, "Yes", "", &s.pending.as_ref().unwrap().id()).is_err() && w.pressed.is_empty(), "{v:#}");
}

#[test]
fn a_new_project_that_stopped_at_a_question_is_ours_afterwards() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let old = mine(&mut w, &own.0, "old/old.ioc");
    send(&mut w, &mut s, &format!("open {old}\nSPI1: Data Size=8"));
    // as after an answered TrustZone question: the new project is there, but the step had not come to its end
    stop_before(&mut s, "SPI1: Data Size=16");
    let new = parse_plan("new STM32F429ZIT6").unwrap();
    s.rest = Some(([new, s.all.clone()].concat(), String::new()));
    s.untitled = w.title.clone();
    w = Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), disk: w.disk, ..Fake::new() };
    let v = send(&mut w, &mut s, "continue");
    assert!(v["status"] == "applied" && s.ours && s.begun.is_some() && s.ioc.is_empty() && w.get("SPI1", "Data Size") == "16", "{v:#}");
}

#[test]
fn a_word_that_is_neither_on_nor_off_is_not_off() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    for (line, why) in [("new STM32F429ZIT6; mpu=perhaps", "mpu"), ("new STM32F429ZIT6; trustzone=onn", "trustzone")] {
        let v = send(&mut w, &mut s, line);
        assert!(v.to_string().contains(&format!("'{why}' is a tick box")) && w.acts == 0, "{v:#}");
    }
    let v = send(&mut w, &mut s, "practice off");
    assert!(v["status"] == "applied" && !s.practice, "{v:#}");
}

#[test]
fn the_chip_is_compared_to_the_last_letter() {
    let known = |n: &str| ["STM32U575ZITxQ", "STM32U575ZITx", "STM32F429ZITx"].contains(&n);
    for (shown, part, same) in [
        ("STM32F429ZITx", "STM32F429ZIT6", true),
        ("STM32F429ZITx", "STM32F429ZIT6TR", true),
        ("STM32F429ZITx", "STM32F429ZIT6E", true),
        ("STM32F429ZITx", "STM32F429ZGT6", false),
        ("STM32F429ZITx", "STM32F429ZIY6", false),
        ("STM32U575ZITxQ", "STM32U575ZIT6Q", true),
        ("STM32U575ZITx", "STM32U575ZIT6Q", false),
        ("STM32U575ZITxQ", "STM32U575ZIT6", false),
        ("", "STM32U575ZIT6", false),
    ] {
        // the grade stands where the x is, so the rest begins after it
        assert_eq!(is_chip(shown, part, known), same, "{shown} {part}");
    }
}

#[test]
fn the_message_that_the_code_is_there_is_not_mixed_up() {
    let close = ["Open Folder".to_string(), "Close".into()];
    assert!(generated("code generation | the code is successfully generated under c:/failsafe/x", &close));
    assert!(!generated("code generation | code generation failed: disk full", &close));
}

#[test]
fn a_question_whose_buttons_come_late_is_answered_by_the_plan() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.bare = 4;
    let v = send(&mut w, &mut s, "new STM32F429ZIT6; trustzone=off");
    assert!(v["status"] == "applied" && w.pressed.contains(&"TrustZone feature available: No".into()), "{v:#}");
}

#[test]
fn a_clock_that_shows_nothing_behind_the_right_source_is_woken_up() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nclock hclk=84");
    w.dead_clock = true;
    let v = send(&mut w, &mut s, "clock hclk=84");
    assert!(v["status"] == "applied" && !w.dead_clock && w.set["mux"] == "PLLCLK" && w.set["hz"] == "84", "{v:#}");
    assert!(lost_track("HCLK is 0 instead of 160.") && !lost_track("HCLK is 80 instead of 160."));
}

#[test]
fn an_old_red_mark_on_the_clock_page_is_gone_when_the_page_opens_again() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nclock hclk=84");
    w.red_clock = true;
    let v = send(&mut w, &mut s, "clock hclk=84");
    assert!(v["status"] == "applied" && !w.red_clock && !v.to_string().contains("first_try"), "{v:#}");
}

#[test]
fn a_plan_with_another_file_does_not_go_on_in_the_project_of_the_plan_before() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let plan = |name: &str| format!("new STM32F429ZIT6\nSPI1: Data Size=16\nsave {}/{name}/{name}.ioc", own.0.display());
    send(&mut w, &mut s, "new STM32F429ZIT6");
    s.begun_for = format!("{}/a/a.ioc", own.0.display()); // the plan for a.ioc stopped before its save line
    let made = |w: &Fake| w.pressed.iter().filter(|p| p.starts_with("New Project")).count();
    let before = (s.clone(), w.title.clone());
    send(&mut w, &mut s, &plan("a"));
    assert_eq!(made(&w), 1, "{:?}", w.pressed);
    (s, w.title, w.file) = (before.0, before.1, String::new());
    let v = send(&mut w, &mut s, &plan("b"));
    assert!(v["status"] == "applied" && made(&w) == 2, "{:?} {v:#}", w.pressed);
}

#[test]
fn a_plan_that_ran_out_of_time_does_not_look_done() {
    let _own = own_folder();
    let mut w = Fake::new();
    let mut r = Runner::new(&mut w, Session::default());
    let done = r.run("new STM32F429ZIT6\nSPI1: Data Size=16", 0.0);
    let v = r.answer(done, 1.0);
    assert!(v["status"] == "not_finished" && v["next"].as_str().unwrap().contains("run continue"), "{v:#}");
}

#[test]
fn a_row_below_the_box_of_a_pin_list_is_scrolled_to() {
    // as seen on a screen of 1280x720: 22 rows, 8 of them in the box
    assert_eq!(list_row(3, 22, 144), (0, 63));
    assert_eq!(list_row(7, 22, 144), (0, 135));
    assert_eq!(list_row(18, 22, 144), (7, 18 * 18 + 9 - 210));
    assert_eq!(list_row(21, 22, 144), (9, 135)); // the end comes before the last step is done
    for (count, view) in [(22, 144), (30, 100), (5, 400)] {
        assert!((0..count).map(|i| list_row(i, count, view).1).all(|y| (9..=view.max(18 * count) - 9).contains(&y) && (view > 18 * count || y <= view - 9)));
    }
}

#[test]
fn a_practice_choice_is_written_to_the_project_it_is_about() {
    let own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let next = mine(&mut w, &own.0, "practice/next/next.ioc");
    let old = mine(&mut w, &own.0, "practice/old/old.ioc");
    w.ask_to_save = Some(("Question", "old.ioc has been modified would you like to save it?", &["Yes", "No"]));
    let v = send(&mut w, &mut s, &format!("practice on\nopen {next}\nsave {next}"));
    let log = |ioc: &str| std::fs::read_to_string(Path::new(ioc).with_file_name(".stm32cubemx_decisions.json")).unwrap_or_default();
    assert!(v["status"] == "applied" && v.to_string().contains("practice choice of the AI") && w.pressed == ["Question: Yes"], "{v:#}");
    assert!(log(&old).contains("ai_practice") && !log(&old).contains("relayed") && log(&next).is_empty());
}

#[test]
fn a_hang_is_counted_from_its_begin_and_not_from_the_begin_of_the_command() {
    let _own = own_folder();
    for (silent, at_once) in [(0.0, false), (500.0, true)] {
        let mut w = Fake { health: Some(Health::Stuck), silent, touched: true, ..Fake::new() };
        let v = send(&mut w, &mut Session::default(), "SPI1: Data Size=8");
        assert!(v["status"] == "needs_user_decision" && (w.t < 10.0) == at_once, "{silent} {} {v:#}", w.t);
    }
}

/// By hand, with a CubeMX that shows an empty project: `cargo test --release st_files -- --ignored --nocapture`.
/// The list of every pin on the screen must be the one that is read from ST's files.
#[test]
#[ignore]
fn the_lists_on_the_screen_are_those_of_st_files() {
    let mut w = crate::mx::Real::new(crate::setup::Mx::find().unwrap());
    assert!(w.connect().unwrap());
    let mut r = Runner::new(&mut w, Session::default());
    r.refresh().ok().unwrap();
    let chip = r.chip().ok().unwrap();
    let (mut seen, mut bad) = (0, vec![]);
    for (name, _, can) in chip.pins.iter().filter(|(n, _, f)| re!(r"^P[A-Z]\d+[^\[]*$").is_match(n) && f.len() > 1) {
        let pin = pin_of(name).to_string();
        let mut shown: Vec<String> = match r.open_pin_list(&pin) {
            Ok((_, items, _)) => items.into_iter().map(|e| e.name).collect(),
            Err(Stop::Fail(why)) => panic!("{why}"),
            Err(_) => panic!("{name}"),
        };
        let mut can = can.clone();
        shown.sort();
        can.sort();
        seen += 1;
        if shown != can {
            let not_in = |a: &[String], b: &[String]| a.iter().filter(|x| !b.contains(x)).cloned().collect::<Vec<_>>();
            bad.push(format!("{name}: only on screen {:?}, only in the files {:?}", not_in(&shown, &can), not_in(&can, &shown)));
        }
    }
    let _ = r.close_pin_list();
    println!("{}: {seen} pins, {} differ\n{}", chip.part, bad.len(), bad.join("\n"));
    assert!(bad.is_empty());
}

/// Each group of a touch controller has its own 'Sampling', and all but the first are folded or out of view.
#[test]
fn of_several_lists_with_one_name_the_one_with_the_value_is_set() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { divider: 320, chip: Some(Chip { ips: vec![("TSC".into(), "x".into())], ..Default::default() }), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "TSC: Sampling=G1_IO2; Sampling=G4_IO1; Filter=Activated");
    assert!(v["status"] == "applied" && failed_at_first().is_empty(), "{v:#}");
    assert_eq!([w.get("TSC", "Group 1 > Sampling"), w.get("TSC", "Group 4 > Sampling"), w.get("TSC", "Filter")], ["G1_IO2", "G4_IO1", "true"]);
    // where only one choice is left CubeMX shows a tick box with its name
    let v = send(&mut w, &mut s, "TSC: NSS Management=Software NSS");
    assert!(v["status"] == "applied" && w.get("TSC", "Software NSS") == "true" && failed_at_first().is_empty(), "{v:#}");
    assert!(send(&mut w, &mut s, "TSC: NSS Management=Hardware NSS")["not_done"].to_string().contains("no setting 'NSS Management' now"));
    let v = send(&mut w, &mut s, "TSC: Group 4 > Sampling=Disable");
    assert!(v["status"] == "applied" && [w.get("TSC", "Group 1 > Sampling"), w.get("TSC", "Group 4 > Sampling")] == ["G1_IO2", "Disable"], "{v:#}");
}

/// The two halves of a SAI have the same settings. A line without the half takes the first one, also when only the other is
/// in view, and says so. What is in use is never overwritten by such a guess.
#[test]
fn of_two_halves_with_the_same_settings_none_is_overwritten() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { divider: 320, chip: Some(Chip { ips: vec![("SAI1".into(), "x".into())], ..Default::default() }), ..Fake::new() }, Session::default());
    let halves = |w: &Fake| ["SAI A > Mode", "SAI B > Mode", "SAI A > Basic", "SAI B > Basic"].map(|k| w.get("SAI1", k));
    let mut line = |w: &mut Fake, text: &str| {
        let v = send(w, &mut s, &format!("SAI1: {text}"));
        assert!(!v.to_string().contains("fits several rows"), "{v:#}");
        (v["status"] == "applied", v["steps"].to_string() + &v["not_done"].to_string())
    };
    for (open, scrolled) in [(false, 0), (true, 0), (true, 120)] {
        (w.groups_open, w.scrolled) = (open, scrolled);
        let (done, said) = line(&mut w, "Mode=Master; I2S/PCM Protocol=Basic");
        assert!(done && said.matches("the first free place was used: 'SAI A'").count() == 1 && halves(&w) == ["Master", "Disable", "true", "false"], "{said}");
        let (done, said) = line(&mut w, "Mode=Slave");
        assert!(!done && said.contains("matches several controls: ['SAI A > Mode', 'SAI B > Mode']") && halves(&w)[..2] == ["Master", "Disable"], "{said}");
        assert!(line(&mut w, "Mode=Master").1.contains("already_set"));
        assert!(line(&mut w, "SAI B > Mode=Slave; SAI B > I2S/PCM Protocol=Basic").0 && halves(&w) == ["Master", "Slave", "true", "true"]);
        // folded again, as after the saved project was opened: each line of the plan is still seen as done
        (w.groups_open, w.scrolled) = (open, scrolled);
        for (text, there) in [("Mode=Master", true), ("Mode=Slave", true), ("SAI B > Mode=Slave", true), ("SAI B > Mode=Master", false)] {
            assert_eq!(line(&mut w, text).1.contains("already_set"), there, "{text}");
            (w.groups_open, w.scrolled) = (open, scrolled);
        }
        assert!(line(&mut w, "SAI B > Mode=Slave").0);
        assert!(!line(&mut w, "Mode=Disable").0 && halves(&w)[..2] == ["Master", "Slave"]);
        // one is on, so it is clear which one shall be off
        assert!(line(&mut w, "SAI A > Mode=Disable").0 && line(&mut w, "Mode=Disable").0 && halves(&w)[..2] == ["Disable", "Disable"]);
        assert!(line(&mut w, "SAI A > Basic=off; SAI B > Basic=off").0);
    }
}

/// A line without its bank keeps to the bank that it took: in the check, in the retry and when all lines are read again.
#[test]
fn a_line_keeps_to_the_group_that_it_took() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { divider: 330, ..Fake::new() }, Session::default());
    let of = |w: &Fake, n: u32| ["Chip Select", "Data", "Wait"].map(|k| w.get("FMC", &format!("Bank {n} > {k}")));
    let all = |v: &Value| v["steps"].to_string() + &v["not_done"].to_string();
    // the second bank is not named: nothing of its lines goes to the first one
    let plan = "FMC: Chip Select=NE1; Data=16 bits\nFMC: Chip Select=NE2; Data=8 bits; Wait=Asynchronous\nFMC: Data=8 bits";
    let v = send(&mut w, &mut s, plan);
    assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 4) && all(&v).matches("Not tried: another line for FMC matches several controls").count() == 3, "{v:#}");
    assert_eq!([of(&w, 1), of(&w, 2)], [["NE1", "16 bits", "Disable"], ["Disable"; 3]]);
    // a later plan may change the only bank that is on
    assert!(send(&mut w, &mut s, "FMC: Data=8 bits")["status"] == "applied" && of(&w, 1)[1] == "8 bits");
    // the third bank has it, but it is out of view
    let v = send(&mut w, &mut s, "FMC: Bank 3 > Chip Select=NE2; Bank 3 > Data=16 bits");
    assert!(v["status"] == "applied", "{v:#}");
    for (open, divider) in [(false, 330), (true, 330), (true, 480)] {
        (w.groups_open, w.scrolled, w.divider) = (open, 0, divider);
        let v = send(&mut w, &mut s, "FMC: Chip Select=NE2");
        assert!(v["status"] == "applied" && all(&v).contains("already_set") && of(&w, 2) == ["Disable"; 3], "{v:#}");
    }
}

/// 'SDRAM 1' of an FMC is a group of the Mode pane and a tab with parameters.
#[test]
fn a_group_and_a_tab_can_have_the_same_name() {
    let _own = own_folder();
    let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
    let tab = El { states: vec!["enabled".into(), "showing".into()], ..el("page tab", "Bank 1", "", [600, 505, 90, 20]) };
    let (mut w, mut s) = (Fake { more: vec![tab], chip, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "FMC: Chip Select=NE1; Bank 1 > Lines=4 bits; Bank 1 > Late=9");
    assert!(v["status"] == "applied" && w.get("FMC", "Bank 1 > Lines") == "4 bits" && w.get("FMC", "Late") == "9", "{v:#}");
    assert!(w.channel == "Bank 1"); // that is where 'Late' was looked for
    // a tick box has the name of a choice
    let chip = Some(Chip { ips: vec![("SAI1".into(), "x".into())], ..Default::default() });
    let tab = El { states: vec!["enabled".into(), "showing".into()], ..el("page tab", "SAI A", "", [600, 505, 90, 20]) };
    let (mut w, mut s) = (Fake { more: vec![tab], chip, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "SAI1: SAI A > Basic=on");
    assert!(v["status"] == "applied" && w.get("SAI1", "SAI A > Basic") == "true", "{v:#}");
}

/// The file differs from a line of an earlier plan with the same words. That is not a line that worked later on.
#[test]
fn a_line_that_failed_is_in_the_answer_also_when_an_earlier_one_had_its_words() {
    let own = own_folder();
    let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
    let (mut w, mut s) = (Fake { divider: 330, chip, ..Fake::new() }, Session::default());
    assert!(send(&mut w, &mut s, "new STM32F429ZIT6\nFMC: Data=16 bits")["status"] == "not_applied"); // no bank is on
    let plan = format!("FMC: Bank 1 > Chip Select=NE1; Dat=8 bits\nFMC: Bank 2 > Chip Select=NE2\nFMC: Data=16 bits\nsave {}", own.0.join("d/d.ioc").display());
    let v = send(&mut w, &mut s, &plan);
    assert!(v["steps"].to_string().contains("differs: FMC: Data=16 bits (") && v["not_done"][0]["step"] == "FMC: Data=16 bits", "{v:#}");
    // a name that was cut short is whole in the plan
    assert!(s.all.iter().flat_map(|s| &s.opts).any(|(k, _)| k == "Bank 1 > Data"), "{:?}", s.all);
}

/// Before any bank is on, `Wait=Disable` has nothing to do. When the project is opened again, it does not switch off or
/// complain about what a later line has switched on.
#[test]
fn a_line_that_had_nothing_to_do_is_not_done_again() {
    let own = own_folder();
    let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
    let (mut w, mut s) = (Fake { divider: 330, chip, ..Fake::new() }, Session::default());
    let plan = format!("new STM32F429ZIT6\nFMC: Wait=Disable\nFMC: Data=8 bits\nFMC: Bank 2 > Chip Select=NE2\nFMC: Bank 2 > Wait=Asynchronous\nSPI1: Data Size=16\nsave {}", own.0.join("n/n.ioc").display());
    let (mut text, mut calls, mut said) = (plan.as_str(), 0, String::new());
    let v = loop {
        let mut r = Runner::new(&mut w, std::mem::take(&mut s));
        let end = r.run(text, 0.01);
        let v = r.answer(end, 1.0);
        s = r.s;
        said += &v["steps"].to_string();
        if v["status"] != "not_finished" {
            break v;
        }
        (text, calls) = ("continue", calls + 1);
        assert!(calls < 50, "{v:#}");
        if !s.reopened && s.rest.as_ref().is_some_and(|(rest, _)| rest.len() == 2) {
            (w.lost_track, w.page) = (true, "SYS".into()); // the FMC is done
        }
    };
    assert!(v["status"] == "applied" && s.reopened && w.get("FMC", "Bank 2 > Wait") == "Asynchronous", "{v:#}");
    // that one had no bank before; which one it got is said
    assert!(w.get("FMC", "Bank 2 > Data") == "8 bits" && said.contains("only one in use was taken: 'Bank 2'"), "{said}");
}

/// Plans for an FMC that do not say everywhere which bank is meant. No bank gets what may be meant for another one.
#[test]
fn a_line_without_its_bank_harms_no_other_bank() {
    let _own = own_folder();
    let off = ["Disable"; 3];
    // each plan, what the first and the second bank have then, and how many lines are not done
    for (plans, first, second, bad) in [
        // greyed out at first: it goes to the bank that is switched on after it
        (&["Data=16 bits; Bank 2 > Chip Select=NE2"][..], off, ["NE2", "16 bits", "Disable"], 0),
        // a plan that failed has no say in the next one
        (&["Data=16 bits", "Bank 1 > Chip Select=NE1; Bank 1 > Data=8 bits\nFMC: Bank 2 > Chip Select=NE2\nFMC: Data=16 bits"], ["NE1", "8 bits", "Disable"], ["NE2", "Disable", "Disable"], 1),
        // each on a line of its own, and a parameter
        (&["Chip Select=NE1\nFMC: Data=16 bits\nFMC: Chip Select=NE2\nFMC: Data=8 bits\nFMC: Mode > Wait=Asynchronous\nFMC: Setup time=9"], ["NE1", "16 bits", "Disable"], off, 4),
        // off for the second bank is not off for the first one
        (&["Chip Select=NE1; Wait=Asynchronous\nFMC: Wait=Disable"], ["NE1", "Disable", "Asynchronous"], off, 1),
        (&["Chip Select=NE1; Wait=Asynchronous", "Wait=Disable"], ["NE1", "Disable", "Disable"], off, 0),
        (&["Bank 1 > Chip Select=NE1; Bank 1 > Wait=Asynchronous\nFMC: Wait=Disable"], ["NE1", "Disable", "Asynchronous"], off, 1),
        // greyed out at first, it fits two banks when it is tried again: the lines after it wait
        (&["Data=16 bits; Bank 1 > Chip Select=NE1; Bank 1 > Data=8 bits; Bank 2 > Chip Select=NE2\nFMC: Wait=Asynchronous"], ["NE1", "8 bits", "Disable"], ["NE2", "Disable", "Disable"], 2),
        (&["Data=16 bits\nFMC: Wait=Asynchronous\nFMC: Bank 1 > Chip Select=NE1; Bank 1 > Data=8 bits\nFMC: Bank 2 > Chip Select=NE2"], ["NE1", "8 bits", "Disable"], ["NE2", "Disable", "Disable"], 2),
        // the same words twice, on two lines or on one, are about two banks
        (&["Bank 1 > Chip Select=NE1; Data=16 bits\nFMC: Bank 2 > Chip Select=NE2; Data=16 bits"], ["NE1", "16 bits", "Disable"], ["NE2", "Disable", "Disable"], 1),
        (&["Bank 1 > Chip Select=NE1; Data=16 bits; Bank 2 > Chip Select=NE2; Data=16 bits"], ["NE1", "16 bits", "Disable"], ["NE2", "Disable", "Disable"], 1),
        (&["Bank 1 > Chip Select=NE1; Data=16 bits\nFMC: Bank 1 > Chip Select=Disable\nFMC: Bank 2 > Chip Select=NE2; Data=16 bits"], ["Disable", "16 bits", "Disable"], ["NE2", "16 bits", "Disable"], 0),
        // where both have it there is nothing to ask
        (&["Bank 1 > Chip Select=NE1; Data=16 bits; Bank 2 > Chip Select=NE2; Bank 2 > Data=16 bits; Data=16 bits"], ["NE1", "16 bits", "Disable"], ["NE2", "16 bits", "Disable"], 0),
        // the old value of a bank that is off is no answer
        (&["Bank 1 > Chip Select=NE1; Bank 1 > Data=16 bits", "Bank 1 > Chip Select=Disable", "Data=16 bits; Bank 2 > Chip Select=NE2"], ["Disable", "16 bits", "Disable"], ["NE2", "16 bits", "Disable"], 0),
        // the value is there only because another line has put it there, and the bank that is meant comes later
        (&["Bank 1 > Chip Select=NE1; Bank 1 > Data=16 bits\nFMC: Data=16 bits\nFMC: Bank 2 > Chip Select=NE2"], ["NE1", "16 bits", "Disable"], ["NE2", "Disable", "Disable"], 1),
        (&["Data=16 bits\nFMC: Bank 1 > Chip Select=NE1; Bank 1 > Data=16 bits\nFMC: Bank 2 > Chip Select=NE2"], ["NE1", "16 bits", "Disable"], ["NE2", "Disable", "Disable"], 1),
        // the same words before and after the line of the first bank
        (&["Data=16 bits\nFMC: Bank 1 > Chip Select=NE1\nFMC: Bank 1 > Data=8 bits\nFMC: Data=16 bits"], ["NE1", "8 bits", "Disable"], off, 1),
        // on and off again, so it is free
        (&["Bank 1 > Chip Select=NE1\nFMC: Bank 1 > Chip Select=Disable\nFMC: Chip Select=NE2"], ["NE2", "Disable", "Disable"], off, 0),
        // off first, then on
        (&["Chip Select=Disable\nFMC: Chip Select=NE1"], ["NE1", "Disable", "Disable"], off, 0),
        (&["Chip Select=NE1", "Chip Select=Disable\nFMC: Chip Select=NE2"], ["NE2", "Disable", "Disable"], off, 0),
        (&["Bank 1 > Chip Select=Disable\nFMC: Chip Select=NE1"], ["NE1", "Disable", "Disable"], off, 0),
    ] {
        let (mut w, mut s) = (Fake { divider: 330, ..Fake::new() }, Session::default());
        let v = plans.iter().map(|p| send(&mut w, &mut s, &format!("FMC: {p}"))).last().unwrap();
        assert_eq!([1, 2].map(|n| ["Chip Select", "Data", "Wait"].map(|k| w.get("FMC", &format!("Bank {n} > {k}")))), [first, second], "{v:#}");
        assert_eq!(v["not_done"].as_array().map_or(0, Vec::len), bad, "{v:#}");
    }
    // a name that is only too short holds nothing else back
    let chip = Some(Chip { ips: vec![("TSC".into(), "x".into())], ..Default::default() });
    let (mut w, mut s) = (Fake { chip, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "TSC: S=on\nTSC: Filter=on");
    assert!(v["not_done"].to_string().contains("'S' matches several names: ['Sampling', 'Shield', 'Software NSS']") && w.get("TSC", "Filter") == "true", "{v:#}");
    // nor does a list with a twin hold back what is there only once
    let v = send(&mut w, &mut s, "TSC: Group 1 > Sampling=G1_IO2; Group 4 > Sampling=G4_IO1\nTSC: Sampling=Disable\nTSC: Filter=off");
    assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 1) && w.get("TSC", "Group 1 > Sampling") == "G1_IO2" && w.get("TSC", "Filter") == "false", "{v:#}");
    // a heading that stands there twice names no group, and a parameter waits as well when a retry was unclear
    for (page, plan, untouched) in [
        ("USBX", "FS > HID > MOUSE=on; HS > HID > MOUSE=on\nUSBX: HID > MOUSE=off\nUSBX: HID > KEYBOARD=on", ["FS > HID > KEYBOARD", "HS > HID > KEYBOARD"]),
        ("FMC", "Data=16 bits; Bank 1 > Chip Select=NE1; Bank 1 > Data=8 bits; Bank 2 > Chip Select=NE2; Late=9", ["Late", "Bank 2 > Data"]),
        ("FMC", "Data=16 bits\nfmc: Bank 1 > Chip Select=NE1; Bank 1 > Data=8 bits; Bank 2 > Chip Select=NE2; Late=9", ["Late", "Bank 2 > Data"]),
    ] {
        let chip = Some(Chip { ips: vec![(page.into(), "x".into())], ..Default::default() });
        let (mut w, mut s) = (Fake { chip, divider: 480, ..Fake::new() }, Session::default());
        let v = send(&mut w, &mut s, &format!("{page}: {plan}"));
        assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 2 && a.iter().all(|n| n["why"].to_string().contains(UNCLEAR))), "{v:#}");
        assert!(untouched.iter().all(|k| ["false", "Disable", "8"].contains(&w.get(page, k).as_str())), "{v:#}");
    }
}

/// The same where ST's files name the groups: a setting that is not shown for a bank that is off, and a box with the name of a value.
#[test]
fn a_line_does_not_count_as_done_by_the_group_of_another_line() {
    let own = own_folder();
    for (page, plan, bad, key, val) in [
        ("FMC", "Bank 1 > Chip Select=NE1; Bank 1 > Lines=4 bits\nFMC: Lines=4 bits\nFMC: Bank 2 > Chip Select=NE2", "FMC: Lines=4 bits", "Bank 2 > Lines", "Disable"),
        ("SAI1", "Mode=Master; I2S/PCM Protocol=Basic\nSAI1: SAI B > Mode=Slave; I2S/PCM Protocol=Basic", "SAI1: I2S/PCM Protocol=Basic", "SAI B > Basic", "false"),
        ("SAI1", "Mode=Master; I2S/PCM Protocol=Basic\nSAI1: Basic=off", "SAI1: Basic=off", "SAI A > Basic", "true"),
        // a wrong value is no unclear line, so the next one goes on
        ("USBX", "FS > HID > MOUSE=on\nUSBX: HID > MOUSE=Disable_Mouse\nUSBX: HID > KEYBOARD=on", "USBX: HID > MOUSE=Disable_Mouse", "FS > HID > KEYBOARD", "true"),
    ] {
        let chip = Some(Chip { ips: vec![(page.into(), "x".into())], ..Default::default() });
        let (mut w, mut s) = (Fake { chip, divider: 480, ..Fake::new() }, Session::default());
        let v = send(&mut w, &mut s, &format!("{page}: {plan}"));
        assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 1 && a[0]["step"] == bad) && w.get(page, key) == val, "{v:#}");
    }
    // all was off, so the first line had nothing to do: the check of the saved file does not switch off what a later one has set
    let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
    let mut w = Fake { chip, divider: 480, ..Fake::new() };
    let v = send(&mut w, &mut Session::default(), &format!("FMC: Wait=Disable\nFMC: Bank 2 > Chip Select=NE2\nFMC: Bank 2 > Wait=Asynchronous\nsave {}", own.0.join("s/s.ioc").display()));
    assert!(v["status"] == "applied" && w.get("FMC", "Bank 2 > Wait") == "Asynchronous" && !v["steps"].to_string().contains("had reset it"), "{v:#}");
    // every bank is off and has the old value: it is set in the bank that is switched on after it
    let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
    let (mut w, mut s) = (Fake { chip, divider: 480, ..Fake::new() }, Session::default());
    for val in ["NE1", "Disable"] {
        send(&mut w, &mut s, &[1, 2, 3].map(|n| format!("FMC: Bank {n} > Chip Select={val}; Bank {n} > Data=16 bits")).join("\n"));
    }
    w.resets = Some(("Bank 2 > Chip Select", "Bank 2 > Data"));
    let v = send(&mut w, &mut s, "FMC: Data=16 bits; Bank 2 > Chip Select=NE2");
    assert!(v["status"] == "applied" && w.get("FMC", "Bank 2 > Data") == "16 bits", "{v:#}");
    // with the group in its name a box is found in the saved file as well
    let ioc = Ioc::parse("Mcu.IP0=SAI1\nSAI1.VirtualMode=AB\n");
    w.chip = Some(Chip { ips: vec![("SAI1".into(), "x".into())], ..Default::default() });
    for (line, saved) in [("Basic=on", true), ("SAI A > Basic=on", true), ("SAI B > Basic=on", false)] {
        let of = check::by_chip(Some(&w), &ioc, |irqs, names| check::compare(&ioc, &parse_plan(&format!("SAI1: {line}")).unwrap(), irqs, names));
        assert_eq!(of[0].1 == Verdict::Saved, saved, "{line}: {:?}", of[0].1);
    }
}

/// The same when the plan is cut in pieces, and when CubeMX has to open the saved project and every line is read again.
#[test]
fn an_unclear_line_stays_unclear_to_the_end_of_the_plan() {
    let own = own_folder();
    for lost in [false, true] {
        let chip = Some(Chip { ips: vec![("FMC".into(), "x".into())], ..Default::default() });
        let (mut w, mut s) = (Fake { divider: 330, chip, ..Fake::new() }, Session::default());
        let file = own.0.join(format!("{lost}/{lost}.ioc"));
        send(&mut w, &mut s, &format!("{PLAN}\nsave {}", file.display()));
        let plan = format!("FMC: Chip Select=Disable\nFMC: Bank 1 > Chip Select=NE1; Data=16 bits; Lines=4 bits; Late=9\nFMC: Chip Select=NE2; Data=8 bits\nTSC: Width=8 bits\nfmc: Bank 2 > Chip Select=NE2\nfmc: Wait=Asynchronous\nSPI1: Data Size=8\nsave {}", file.display());
        let (mut text, mut cuts) = (plan.as_str(), 0);
        let v = loop {
            let mut r = Runner::new(&mut w, std::mem::take(&mut s));
            let done = r.run(text, 0.01);
            let v = r.answer(done, 1.0);
            s = r.s;
            if v["status"] != "not_finished" {
                break v;
            }
            (cuts, text) = (cuts + 1, "continue");
            assert!(cuts < 99, "{v:#}");
            if lost && !s.reopened && s.rest.as_ref().is_some_and(|(rest, _)| rest.len() == 2) {
                (w.lost_track, w.page) = (true, "SYS".into()); // the FMC is done, SPI1 and the save are left
            }
        };
        assert!(cuts > 1 && s.reopened == lost, "{cuts} {v:#}");
        let left: Vec<&str> = v["not_done"].as_array().unwrap().iter().filter_map(|n| n["step"].as_str()).collect();
        assert_eq!(left, ["FMC: Chip Select=NE2", "FMC: Data=8 bits", "fmc: Wait=Asynchronous"], "{v:#}");
        assert_eq!([1, 2].map(|n| ["Chip Select", "Data", "Wait"].map(|k| w.get("FMC", &format!("Bank {n} > {k}")))), [["NE1", "16 bits", "Disable"], ["NE2", "Disable", "Disable"]]);
    }
}

/// What a line without its group took is in the plan, so a start after a crash and the check of the saved file mean the same.
#[test]
fn the_group_that_a_line_took_outlives_a_crash_and_the_save() {
    let own = own_folder();
    let chip = || Some(Chip { ips: ["FMC", "SAI1", "USBX"].map(|ip| (ip.into(), "x".into())).to_vec(), ..Default::default() });
    // CubeMX is gone before the second plan begins, or at one of its clicks. The first plan is not saved, and has an unclear line
    let run = |at: usize| {
        let file = own.0.join(format!("g{at}/g{at}.ioc"));
        let (mut w, mut s) = (Fake { divider: 330, chip: chip(), ..Fake::new() }, Session::default());
        send(&mut w, &mut s, "new STM32F429ZIT6\nFMC: Chip Select=NE1; Data=16 bits\nFMC: Chip Select=NE2\nSAI1: Mode=Master; Data Size=16");
        let begun = w.acts;
        w.health = (at == 0).then_some(Health::Gone);
        w.crash_at = vec![begun + at];
        let v = send(&mut w, &mut s, &format!("FMC: Data=8 bits\nFMC: Bank 2 > Chip Select=NE2; Bank 2 > Data=16 bits\nFMC: Late=9\nFMC: Chip Select=NE2\nFMC: Wait=Asynchronous\nSAI1: SAI B > Mode=Slave\nSAI1: Mode=Slave\nsave {}", file.display()));
        let banks = [1, 2].map(|n| ["Chip Select", "Data", "Wait"].map(|k| w.get("FMC", &format!("Bank {n} > {k}"))));
        assert_eq!(banks, [["NE1", "8 bits", "Disable"], ["NE2", "16 bits", "Disable"]], "crash at {at}: {v:#}");
        assert_eq!([w.get("SAI1", "SAI A > Mode"), w.get("SAI1", "SAI B > Mode"), w.get("SAI1", "Data Size"), w.get("FMC", "Late")], ["Master", "Slave", "16", "9"], "crash at {at}: {v:#}");
        let left: Vec<&str> = v["not_done"].as_array().unwrap().iter().filter_map(|n| n["step"].as_str()).collect();
        assert_eq!(left, ["FMC: Chip Select=NE2", "FMC: Wait=Asynchronous", "SAI1: Mode=Slave"], "crash at {at}: {v:#}");
        (w.acts - begun, w.starts)
    };
    let (all, starts) = run(usize::MAX / 2); // no crash
    assert!(all > 10 && starts == 1);
    for at in 0..=all {
        assert_eq!(run(at).1, 2, "crash at {at}");
    }
    // that the file does not have what an earlier plan was refused is no news
    let (mut w, mut s) = (Fake { chip: chip(), ..Fake::new() }, Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nSAI1: Mode=Master\nSAI1: Mode=Slave");
    w.health = Some(Health::Gone);
    let v = send(&mut w, &mut s, &format!("SAI1: Data Size=16\nsave {}", own.0.join("n/n.ioc").display()));
    assert!(v["status"] == "applied" && w.get("SAI1", "SAI A > Mode") == "Master", "{v:#}");
    // a line that failed in the plan before is not taken for the one with the same words
    let (mut w, mut s) = (Fake { divider: 330, chip: chip(), ..Fake::new() }, Session::default());
    send(&mut w, &mut s, "new STM32F429ZIT6\nFMC: Data=16 bits");
    w.health = Some(Health::Gone);
    let v = send(&mut w, &mut s, "FMC: Bank 1 > Chip Select=NE1\nFMC: Data=16 bits\nFMC: Data=8 bits");
    assert!(v["not_done"].to_string().contains("FMC: Data=8 bits") && w.get("FMC", "Bank 1 > Data") == "16 bits", "{v:#}");
    // both halves had it, and a later line takes it from one of them
    let file = own.0.join("h/h.ioc").display().to_string();
    let (mut w, mut s) = (Fake { chip: chip(), ..Fake::new() }, Session::default());
    send(&mut w, &mut s, "SAI1: SAI A > Mode=Master; SAI B > Mode=Master");
    w.resets = Some(("SAI B > Basic", "SAI A > Mode"));
    let v = send(&mut w, &mut s, &format!("SAI1: Mode=Master\nSAI1: SAI B > Basic=on\nsave {file}"));
    assert!(v["status"] == "applied" && w.get("SAI1", "SAI A > Mode") == "Master", "{v:#}");
    // an unclear line does not hold back the repair of the saved file, and is still said after it: the second one here
    send(&mut w, &mut s, "SAI1: SAI B > Mode=Disable");
    (w.resets, w.forgets) = (None, 1);
    let v = send(&mut w, &mut s, &format!("SAI1: Data Size=16\nSAI1: Mode=Master\nSAI1: Mode=Master\nsave {file}"));
    assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 1 && a[0]["step"] == "SAI1: Mode=Master"), "{v:#}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("SAI1.Data Size=16"), "{v:#}");
    // refused, it is reported once, also when the file is checked
    send(&mut w, &mut s, "SAI1: SAI A > Mode=Disable; SAI B > Mode=Disable");
    for (page, set, val, old, why) in [("SAI1", "SAI A > Mode", "Slave", "Master", "CubeMX refused 'Slave'"), ("USBX", "FS > HID > KEYBOARD", "on", "false", "did not change")] {
        w.revert_on_ok = Some((page, set, old));
        let v = send(&mut w, &mut s, &format!("{page}: {}={val}\nsave {file}", set.split_once(" > ").unwrap().1));
        assert!(v["not_done"].as_array().is_some_and(|a| a.len() == 1 && a[0]["why"].to_string().contains(why)), "{v:#}");
    }
    w.revert_on_ok = None;
    // both boxes are ticked, and no value of a box is wrong because of that
    send(&mut w, &mut s, "USBX: FS > HID > MOUSE=on; HS > HID > MOUSE=on");
    let v = send(&mut w, &mut s, "USBX: HID > MOUSE=Disable_Mouse");
    assert!(v["not_done"].to_string().contains("Disable_Mouse") && w.get("USBX", "FS > HID > MOUSE") == "true", "{v:#}");
}

/// CubeMX refuses the half that a line took: that half is named and tried again, whatever the other one has.
#[test]
fn a_refused_half_is_not_taken_for_the_other_one() {
    let _own = own_folder();
    for (old, scrolled) in [("Disable", 0), ("Slave", 0), ("Disable", 120)] {
        let chip = Some(Chip { ips: vec![("SAI1".into(), "x".into())], ..Default::default() });
        let (mut w, mut s) = (Fake { divider: 320, chip, scrolled, groups_open: true, revert_on_ok: Some(("SAI1", "SAI A > Mode", old)), ..Fake::new() }, Session::default());
        let v = send(&mut w, &mut s, "SAI1: Mode=Master; SAI B > Mode=Master");
        assert!(v["not_done"].to_string().contains(&format!("CubeMX refused 'Master' (it shows '{old}')")), "{v:#}");
        assert_eq!(["SAI A > Mode", "SAI B > Mode"].map(|k| w.get("SAI1", k)), [old, "Master"]);
        // sent again on its own it is there already, and the answer says where
        w.revert_on_ok = None;
        let v = send(&mut w, &mut s, "SAI1: Mode=Master");
        assert!(v["steps"].to_string().contains("so the one in use was taken: 'SAI B'") && w.get("SAI1", "SAI A > Mode") == old, "{v:#}");
        send(&mut w, &mut s, "SAI1: SAI A > Mode=Disable; SAI B > Mode=Disable");
        // a tick box with the name of a choice, the beginning of a name, and a page without ST's names
        (w.groups_open, w.scrolled) = (true, 120);
        let v = send(&mut w, &mut s, "SAI1: Basic=on");
        assert!(v["steps"].to_string().contains("the first free place was used: 'SAI A'") && [w.get("SAI1", "SAI A > Basic"), w.get("SAI1", "SAI B > Basic")] == ["true", "false"], "{v:#}");
    }
}

/// USBX has the group HID in both halves: every heading that a line names counts, not only the last one.
#[test]
fn a_group_is_found_by_all_its_headings() {
    let row = |above: &str, name: &str| El { col_header: above.into(), ..el("check box", name, "", [0, 0, 9, 9]) };
    let mut rows = [row("FS > Class FS > HID", "MOUSE"), row("FS > Class FS", "MSC"), row("HS > Class HS > HID", "MOUSE"), row("HS > Class HS", "MSC")];
    let at = |rows: &[El], key: &str| control(rows, key, "on", None).ok().flatten();
    assert_eq!(["HS > Class HS > HID > MOUSE", "HS > HID > MOUSE", "Class FS > HID > MOUSE", "Class HS > MSC", "FS > Class HS > MSC", "MSC"].map(|k| at(&rows, k)), [Some((2, Fit::Sure)), Some((2, Fit::Sure)), Some((0, Fit::Sure)), Some((3, Fit::Sure)), None, Some((1, Fit::Guess))]);
    // greyed out it cannot be the one, such as the settings of an FMC bank without a chip select
    rows[1].states.clear();
    assert_eq!(at(&rows, "MSC"), Some((3, Fit::Only)));
    // all of them greyed out: the answer is that, and not a question
    rows.iter_mut().for_each(|r| (r.states, r.checked_state) = (vec![], "true".into()));
    assert!(control(&rows, "MSC", "off", None).is_ok_and(|c| c == Some((1, Fit::No))));
    rows.iter_mut().take(3).for_each(|r| r.checked_state = "false".into());
    assert_eq!(at(&rows, "HS > MSC"), Some((3, Fit::Sure)));
    assert!(control(&rows, "MSC", "off", None).is_ok_and(|c| c == Some((3, Fit::No)))); // the one that is on
}

/// A message with nothing to choose from is read and passed on. One that tells of trouble still goes to the user.
#[test]
fn a_notice_is_no_question() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    w.dialogs.push_back(("Configuration warning", "The write FIFO enable/disable feature applies to all NOR/PSRAM banks.", &["OK"]));
    let v = send(&mut w, &mut s, "TSC: Width=8 bits");
    assert!(v["status"] == "applied" && w.pressed == ["Configuration warning: OK"] && steps(&v).iter().any(|s| s.contains("CubeMX said: Configuration warning") && s.contains("all NOR/PSRAM banks")), "{v:#}");
    for (title, text, buttons) in [("Warning", "The pin conflict cannot be solved", &["OK"][..]), ("Warning", "Your pins will be reset", &["OK"]), ("Warning", "Go on with the other pins?", &["OK", "Cancel"]), ("Update", "A new package was installed", &["OK"]), ("Warning", "Two banks are used", &["OK", "Finish"]), ("Warning", "", &["OK"])] {
        w.dialogs.push_back((title, text, buttons));
        let v = send(&mut w, &mut s, "TSC: Width=24 bits");
        assert!(v["status"] == "needs_user_decision" && w.dialogs.len() == 1, "{v:#}");
        (w.dialogs, s.pending) = (Default::default(), None);
    }
}

/// The number of address lines of FMC is not a list but a field with arrows.
#[test]
fn a_field_with_arrows_in_the_mode_pane_is_set() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake::new(), Session::default());
    let v = send(&mut w, &mut s, "TSC: Width=24 bits");
    assert!(v["status"] == "applied" && w.get("TSC", "Width") == "24 bits" && failed_at_first().is_empty(), "{v:#}");
    let v = send(&mut w, &mut s, "TSC: Width=26 bits");
    assert!(v["not_done"].to_string().contains("On offer") && w.get("TSC", "Width") == "24 bits", "{v:#}");
}

/// 'Address valid' and 'Timing Time (ns)' are other settings than 'Address' and 'Timing', which cannot be set now.
#[test]
fn a_setting_is_not_mixed_up_with_one_that_has_a_longer_name() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { chip: Some(Chip { ips: vec![("TSC".into(), "x".into())], ..Default::default() }), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "TSC: Address=8 bits; Timing=0x20");
    let why = v["not_done"].to_string();
    assert!(why.contains("no setting 'Address' now. ST has a setting with this name") && why.contains("'Timing' is read-only now and shows '0x10'"), "{v:#}");
    assert_eq!([w.get("TSC", "Address valid"), w.get("TSC", "Timing Time (ns)")], ["false", "5"]);
    // the value that it has already is right, and one that another line sets free is set at the end
    assert_eq!(send(&mut w, &mut s, "TSC: Timing=0x10")["status"], "applied");
    let v = send(&mut w, &mut s, "TSC: Timing=0x20\nSPI1: Mode=Transmit Only Master");
    assert!(v["status"] == "applied" && w.get("TSC", "Timing") == "0x20" && steps(&v).iter().any(|s| s.ends_with("(worked at the end)")), "{v:#}");
}

/// The user clicks while the new project loads and asks about TrustZone: the question stays answered by the plan.
#[test]
fn a_new_project_goes_on_where_the_user_came_in() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { bare: 3, ..Fake::new() }, Session::default());
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    r.starting = "STM32F429ZIT6".into();
    r.s.title = "STM32CubeMX old.ioc: STM32F429ZITx".into();
    r.w.title = "STM32CubeMX Untitled: STM32F429ZITx".into();
    r.w.dialogs.push_back(("TrustZone feature available", "Do you want to create a new project :", &["No", "Yes"]));
    r.w.user_until = 1.0;
    let done = r.op_new(&parse_plan("new STM32F429ZIT6; trustzone=off").unwrap()[0]);
    assert!(done.is_ok() && r.receipts.last().is_some_and(|r| r.status == DONE) && r.starting.is_empty(), "{:?}", r.receipts);
    assert_eq!(w.pressed, ["TrustZone feature available: No"]);
}

/// CubeMX counts in the background: a save in between has the old clock of a bus, and rates that are worked out with it.
#[test]
fn an_old_clock_in_the_file_is_counted_again() {
    let own = own_folder();
    let plan = |n: &str| format!("new STM32F429ZIT6\nclock source=PLL\nsave {}", own.0.join(format!("{n}/{n}.ioc")).display());
    let (mut w, mut s) = (Fake { old_clock: 2, ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, &plan("a"));
    assert!(v["status"] == "applied" && w.old_clock == 0 && v["doubts"].is_null() && !s.reopened && failed_at_first().iter().any(|(f, how)| f == "saved clock" && how.contains("source")), "{v:#}");
    // one that stays is said, and the project is opened again once only
    w.old_clock = 1000;
    let v = send(&mut w, &mut s, &plan("b"));
    assert!(v["status"] == "applied" && s.reopened && v["doubts"].to_string().contains("APB1 is 80 MHz in the saved file"), "{v:#}");
}

#[test]
fn ambiguous_rows_in_a_section_and_unknown_clock_options_fail_instead_of_guessing() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { ranks: 2, ..Fake::new() }, Session::default());
    // Unknown clock option (typo) must fail instead of returning applied
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\nclock hcl=84");
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("Unknown clock option"), "{v:#}");
    // Peripheral clock mux works and sets its radio button, also when it is out of view
    w.clock_cut = true;
    let v = send(&mut w, &mut s, "clock lptim1=LSE");
    assert!(v["status"] == "applied" && w.set.get("lptim1_mux").map(String::as_str) == Some("LSE"), "{v:#}");
    // Ambiguous partial name inside a section must fail instead of silently picking the first row
    let v = send(&mut w, &mut s, "ADC1: A > Rat=5");
    assert!(v["status"] == "not_applied" && v["not_done"].to_string().contains("fits several rows in 'A'"), "{v:#}");
    assert_eq!(w.get("ADC1", "A > Ratio"), "1");
    // Exact name inside the same section still succeeds
    let v = send(&mut w, &mut s, "ADC1: A > Ratio=5");
    assert!(v["status"] == "applied" && w.get("ADC1", "A > Ratio") == "5", "{v:#}");
    // Software GPDMA must set Direction=Memory To Memory and both increments
    let (mut w, mut s) = (Fake { chip: Some(small_chip()), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "new STM32F429ZIT6\ndma SW");
    assert_eq!(w.get("GPDMA1", "CH0 > Direction"), "Memory To Memory", "{v:#}");
    assert_eq!(w.get("GPDMA1", "CH0 > Request"), "SoftWare", "{v:#}");
    assert_eq!(w.get("GPDMA1", "CH0 > Source Address Increment After Transfer"), "Enabled", "{v:#}");
    assert_eq!(w.get("GPDMA1", "CH0 > Destination Address Increment After Transfer"), "Enabled", "{v:#}");
    assert!(!v["steps"].to_string().contains("Peripheral To Memory assumed"), "{v:#}");
    // Clock mux name matching across shared and single muxes
    let muxes = ["System Clock Mux", "PLL1 Source Mux", "LPTIM1 Clock Mux", "LPTIM3,4 Clock Mux", "ADC,DAC Clock Mux", "DAC Clock Mux", "SDMMC1,2 Clock Mux", "CLK48 Clock Mux", "USART1 Clock Mux", "ADF1 Clock Mux", "OCTOSPI Clock Mux"];
    assert_eq!(match_clock_mux(&muxes, "lptim1").as_deref(), Ok("LPTIM1 Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "lptim4").as_deref(), Ok("LPTIM3,4 Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "adc").as_deref(), Ok("ADC,DAC Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "dac").as_deref(), Ok("DAC Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "sdmmc2").as_deref(), Ok("SDMMC1,2 Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "ck48").as_deref(), Ok("CLK48 Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "adf").as_deref(), Ok("ADF1 Clock Mux"));
    assert_eq!(match_clock_mux(&muxes, "octospi1").as_deref(), Ok("OCTOSPI Clock Mux"));
    assert!(match_clock_mux(&muxes, "hcl").unwrap_err().contains("Unknown clock option"));
}

#[test]
fn toolchain_runs_before_first_save_and_handles_no_drive_cleanly() {
    let own = own_folder();
    let file = own.0.join("practice/a/a.ioc");
    let (mut w, mut s) = (Fake { no_drive: true, ..Fake::new() }, Session::default());
    w.after_generate = vec![DONE_MESSAGE];
    let v = send(&mut w, &mut s, &format!("practice on\n{PLAN}\nsave {}\nbuild", file.display()));
    assert_eq!(v["status"], "applied", "{v:#}");
    // Toolchain runs before Save Project As (matching 0.2.3 LibraryCopy=0 behavior), handling Project Manager Settings cleanly without reopen
    assert!(!s.reopened, "{v:#}");
    let list = steps(&v);
    let tc_pos = list.iter().position(|st| st.contains("toolchain CMake")).unwrap();
    let save_pos = list.iter().position(|st| st.contains("save ")).unwrap();
    assert!(tc_pos < save_pos, "{v:#}");
    assert_eq!(list.iter().filter(|st| st.contains("save ")).count(), 1, "{v:#}");
}

/// A mode refused while sibling modes on the same peripheral remain is not retried 3x with page leave/reopen before those siblings run.
#[test]
fn refused_mode_defers_to_sibling_modes_and_reuses_snapshot_cache() {
    let _own = own_folder();
    let (mut w, mut s) = (Fake { page: "TIM2".into(), ..Fake::new() }, Session::default());
    let v = send(&mut w, &mut s, "TIM2: Channel1=Indirect; Channel2=Direct");
    assert_eq!(v["status"], "applied", "{v:#}");
    assert_eq!((w.get("TIM2", "Channel1"), w.get("TIM2", "Channel2")), ("Indirect".into(), "Direct".into()));
    // Without defer_mode, Channel1 took 3 tries + leaving TIM2 to GPIO + returning (~24+ acts and >8s).
    assert!(w.acts <= 8 && w.t < 1.0, "acts={} t={:.2} {v:#}", w.acts, w.t);
    // Snapshot cache reuses tables=true for tables=false and panes() does not clear seen.
    let mut w = Fake { page: "SPI1".into(), ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.look("", true).is_ok());
    let before = r.w.snaps;
    assert!(r.look("", false).is_ok());
    assert!(r.panes().is_ok());
    assert_eq!(r.w.snaps, before, "expected cached snapshot reuse with zero extra snaps");
}

#[test]
fn cropped_picture_maps_window_coordinates_accurately() {
    let mut rgb = vec![255; 20 * 10 * 3];
    // Pixel at window-relative (105, 53) maps to crop-local (5, 3) when ox=100, oy=50.
    let idx = (3 * 20 + 5) * 3;
    rgb[idx..idx + 3].copy_from_slice(&[0, 204, 68]);
    let crop = Picture { ox: 100, oy: 50, w: 20, h: 10, rgb };
    assert_eq!(crop.at(105, 53), [0, 204, 68]);
    assert_eq!(crop.at(100, 50), [255, 255, 255]);
    assert_eq!(crop.at(99, 53), [0, 0, 0]);
    assert_eq!(crop.at(120, 53), [0, 0, 0]);
    assert_eq!(chip_box(&crop, [100, 50, 120, 60], false), Some([105, 53, 106, 54]));
}

/// On STM32U5G9/U5A5, the radio button of the previous System Clock Mux input (HSE) sits at dy=+1 below the PLLCLK
/// label, while PLLCLK's own radio button sits at dy=+26. mux_radio must pick PLLCLK's own radio, not HSE's.
#[test]
fn mux_radio_ignores_previous_row_radio_at_dy_one() {
    let mut w = Fake { tab: "Clock Configuration".into(), ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    let head = el("label", "System Clock Mux", "", [625, 421, 218, 20]);
    let mut hse_rad = El { checked_state: "false".into(), ..el("radio button", "", "", [677, 517, 16, 22]) };
    hse_rad.states.clear(); // disabled HSE radio at cy=528 (dy=+1 from PLLCLK label cy=527)
    let pll_rad = El { checked_state: "false".into(), ..el("radio button", "", "", [677, 542, 16, 22]) }; // cy=553 (dy=+26)
    let snap = Snap {
        ok: true,
        elements: vec![
            head.clone(),
            el("label", "HSE", "", [648, 494, 40, 20]),
            el("label", "PLLCLK", "", [638, 517, 50, 20]),
            hse_rad,
            pll_rad.clone(),
        ],
        ..Default::default()
    };
    r.seen.push((String::new(), false, r.w.now(), Rc::new(snap)));
    let picked = r.mux_radio(&head, "PLLCLK").ok().flatten();
    assert_eq!(picked, Some(pll_rad));
}

/// A clipped chip box (like rn4-e902 when the middle pane hides the left side of the chip) clicks Best fit and waits
/// until the unclipped box settles, so PA5 and PB7 hit their real pins instead of PE8 / the middle pane.
#[test]
fn clipped_chip_triggers_best_fit_before_clicking_pin() {
    let chip = Chip {
        part: "STM32U575ZITxQ".into(),
        package: "LQFP144".into(),
        pins: vec![("PA5".into(), "40".into(), vec!["GPIO_Output".into()]), ("PB7".into(), "136".into(), vec!["GPIO_Output".into()])],
        ..Default::default()
    };
    let area = [1135, 217, 1888, 1009];
    assert!(chip_clipped(&chip, area, [1135, 333, 1455, 901], false, None));
    assert!(!chip_clipped(&chip, area, [1231, 333, 1799, 901], false, None));
    let mut w = Fake { title: "STM32CubeMX Untitled: STM32U575ZITxQ".into(), chip: Some(chip), chip_rect: Some([1135, 333, 1455, 901]), ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    let (pa5, _) = r.pin_spot("PA5", false).ok().unwrap();
    let (pb7, _) = r.pin_spot("PB7", false).ok().unwrap();
    // After Best fit -> [1231, 333, 1799, 901] (568x568): PA5 is at ~1306, PB7 at ~1378 (both inside the canvas)
    assert!((pa5.cx() - 1306).abs() <= 2 && (pa5.cy() - 888).abs() <= 2, "PA5={pa5:?}");
    assert!((pb7.cx() - 1378).abs() <= 2 && (pb7.cy() - 346).abs() <= 2, "PB7={pb7:?}");
}

/// While CubeMX's HCLK solver shows a modal progress dialog, SYSCLK is hidden; set_hclk must keep waiting for it
/// instead of breaking out early while HCLK is still at its old value.
#[test]
fn set_hclk_waits_through_search_progress_dialog() {
    let _own = own_folder();
    let mut w = Fake { tab: "Clock Configuration".into(), search_ticks: 4, ..Fake::new() };
    w.set.insert("mux".into(), "PLLCLK".into());
    w.set.insert("hz".into(), "50".into());
    let mut r = Runner::new(&mut w, Session::default());
    let res = r.set_hclk("168", false);
    assert_eq!(res.ok(), Some(DONE));
    assert_eq!(w.set.get("hz").map(String::as_str), Some("168"));
}

/// If a notice dialog closes and reverts a value in set_mode or set_param, the wait loop must re-read after
/// answering the dialog rather than returning the pre-dialog ok.
#[test]
fn set_mode_and_set_param_reread_value_after_dialog() {
    let _own = own_folder();
    // Mode combo box
    let mut w = Fake { page: "SPI1".into(), revert_on_ok: Some(("SPI1", "Mode", "Disable")), ..Fake::new() };
    let mut s = Session::default();
    let v = send(&mut w, &mut s, "SPI1: Mode=Transmit Only Master");
    assert_eq!(v["status"], "not_applied", "{v:#}");
    // Mode checkbox
    let mut w = Fake { page: "ADC1".into(), revert_on_ok: Some(("ADC1", "IN0", "false")), ..Fake::new() };
    let mut s = Session::default();
    let v = send(&mut w, &mut s, "ADC1: IN0=on");
    assert_eq!(v["status"], "not_applied", "{v:#}");
    // Parameter cell
    let mut w = Fake { page: "SPI1".into(), revert_on_ok: Some(("SPI1", "Data Size", "8")), ..Fake::new() };
    let mut s = Session::default();
    let v = send(&mut w, &mut s, "SPI1: Data Size=16");
    assert_eq!(v["status"], "not_applied", "{v:#}");
}

/// Reproduces new-e903a: when CubeMX leaves the old dirty TrustZone project open after Warning: New Project -> No,
/// `new` must NOT pass or run the new plan inside the old project; it must fail with a clear reason.
#[test]
fn new_fails_clearly_when_old_project_stays_open() {
    let _own = own_folder();
    // Case 1: Start Project pops Warning: New Project -> user answers No -> CubeMX keeps the old Untitled* TZ project open.
    let mut w = Fake {
        title: "STM32CubeMX Untitled*: STM32F429ZITx".into(),
        keep_old_on_new: true,
        tz_on: true,
        project_gen: 1,
        ..Fake::new()
    };
    let mut s = Session { untitled: "-".into(), ..Session::default() };
    let v = send(&mut w, &mut s, "new STM32F429ZIT6; trustzone=off\nSPI1: Mode=Transmit Only Master");
    assert_eq!(v["status"], "needs_user_decision", "{v:#}");
    let ask = s.pending.clone().unwrap();
    let mut r = Runner::new(&mut w, std::mem::take(&mut s));
    assert!(r.answered(&ask, "No", "user", "no").is_ok());
    s = r.s;
    let v = send(&mut w, &mut s, "continue");
    assert_eq!(v["status"], "not_applied", "{v:#}");
    assert!(v["not_done"].to_string().contains("kept the previous project open") || v["not_done"].to_string().contains("not a new"), "{v:#}");
    // Nothing of the new plan ran inside the old project.
    assert_eq!(w.get("SPI1", "Mode"), "Disable");

    // Case 2: Even if a question interrupted new before begin(), a dirty Untitled* or unchanged title must not be accepted.
    let mut w = Fake { title: "STM32CubeMX Untitled*: STM32F429ZITx".into(), keep_old_on_new: true, tz_on: true, project_gen: 2, ..Fake::new() };
    let mut s = Session { untitled: "STM32CubeMX Untitled*: STM32F429ZITx".into(), begun: None, ..Session::default() };
    let v = send(&mut w, &mut s, "new STM32F429ZIT6; trustzone=off\nSPI1: Mode=Transmit Only Master");
    assert_ne!(v["status"], "applied", "{v:#}");
    assert_eq!(w.get("SPI1", "Mode"), "Disable");

    // Case 3: Even if a clean Untitled with the same chip stays open with TrustZone ON when plan asked trustzone=off, new must fail.
    let mut w = Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), tz_on: true, project_gen: 3, ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    r.starting = "STM32F429ZIT6".into();
    r.starting_old = Some(("STM32CubeMX old.ioc: STM32F429ZITx".into(), Some("gen2".into())));
    let step = parse_plan("new STM32F429ZIT6; trustzone=off").unwrap().remove(0);
    let res = r.new_loads("STM32F429ZIT6", &step);
    assert!(matches!(res, Err(Stop::Fail(ref why)) if why.contains("TrustZone on, not off")), "{:?}", res.err().map(|_| "err"));

    // Case 4: Right after new with trustzone=on, FindPeripheralComboBox may still show stale items (e.g. NVIC from a prior F4 chip)
    // and no TrustZone radio buttons yet; new must NOT falsely reject it.
    let mut w = Fake { title: "STM32CubeMX Untitled: STM32F429ZITx".into(), tz_on: false, project_gen: 4, ..Fake::new() };
    let mut r = Runner::new(&mut w, Session::default());
    r.starting = "STM32F429ZIT6".into();
    r.starting_old = Some(("STM32CubeMX old.ioc: STM32F446RETx".into(), Some("gen3".into())));
    let step = parse_plan("new STM32F429ZIT6; trustzone=on").unwrap().remove(0);
    assert_eq!(r.new_loads("STM32F429ZIT6", &step).ok(), Some(DONE));
}

/// QFN packages (UFQFPN/VFQFPN/UQFN/VQFPN) mix pin colours with the grey body (never matching PIN_COLOURS) and paint
/// signal/user labels outside all four edges. pin_spot must still recognise the chip square and hit pins on all 4 sides.
#[test]
fn qfn_chip_box_finds_blended_pins_and_ignores_outside_labels() {
    let chip = Chip {
        part: "STM32WBA52CGUx".into(),
        package: "UFQFPN48".into(),
        pins: vec![
            ("PB12".into(), "1".into(), vec!["GPIO_Output".into()]),
            ("PA0".into(), "13".into(), vec!["GPIO_Output".into()]),
            ("PA15".into(), "25".into(), vec!["GPIO_Output".into()]),
            ("PA10".into(), "45".into(), vec!["GPIO_Output".into()]),
        ],
        ..Default::default()
    };
    let mut rgb = vec![255; 1920 * 1080 * 3];
    let mut put = |x: i32, y: i32, c: [u8; 3]| {
        let i = ((y * 1920 + x) * 3) as usize;
        rgb[i..i + 3].copy_from_slice(&c);
    };
    // Draw a synthetic 410x410 UFQFPN48 chip at [1308, 412, 1718, 822]: grey body, blended gradient pins, white ST logo in center, 1px fringe.
    for y in 412..822 {
        for x in 1308..1718 {
            let border = y == 412 || y == 821 || x == 1308 || x == 1717;
            let logo = (1450..1580).contains(&x) && (560..670).contains(&y);
            let pin_band = !(1354..1672).contains(&x) || !(458..776).contains(&y);
            let c = if border {
                [28, 29, 30]
            } else if logo {
                [255, 255, 255]
            } else if pin_band {
                [159 - ((y - 412) / 40) as u8, 168 - ((y - 412) / 40) as u8, 173 - ((y - 412) / 40) as u8]
            } else {
                [120, 126, 130]
            };
            put(x, y, c);
        }
    }
    // 1px anti-aliased light grey fringe around the chip border (like CubeMX paints)
    for x in 1307..1719 {
        put(x, 411, [242, 242, 242]);
        put(x, 822, [243, 243, 243]);
    }
    for y in 411..823 {
        put(1307, y, [240, 240, 240]);
        put(1718, y, [236, 236, 236]);
    }
    // Draw pin labels ("LED_A", "GPIO_Output") outside all four sides of the QFN chip
    for dx in 0..70 {
        for dy in 0..9 {
            if dx % 6 < 4 && dy % 3 != 1 {
                put(1225 + dx, 467 + dy, [20, 20, 20]); // left label
                put(1730 + dx, 758 + dy, [20, 20, 20]); // right label
            }
        }
    }
    for dy in 0..55 {
        for dx in 0..9 {
            if dy % 6 < 4 && dx % 3 != 1 {
                put(1365 + dx, 834 + dy, [20, 20, 20]); // bottom label
                put(1490 + dx, 345 + dy, [20, 20, 20]); // top label
            }
        }
    }
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32WBA52CGUx".into(),
        chip: Some(chip),
        chip_rect: Some([1308, 412, 1718, 822]),
        custom_rgb: Some(rgb),
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    // All four sides must resolve cleanly with exact QFN geometry (pitch = 410 / 15.5 = 26.45, depth = 46.29)
    let (pb12, _) = r.pin_spot("PB12", false).ok().expect("left QFN pin PB12 must be found");
    let (pa0, _) = r.pin_spot("PA0", false).ok().expect("bottom QFN pin PA0 must be found");
    let (pa15, _) = r.pin_spot("PA15", false).ok().expect("right QFN pin PA15 must be found");
    let (pa10, _) = r.pin_spot("PA10", false).ok().expect("top QFN pin PA10 must be found");
    assert!((pb12.cx() - 1331).abs() <= 2 && (pb12.cy() - 472).abs() <= 2, "PB12={pb12:?}");
    assert!((pa0.cx() - 1368).abs() <= 2 && (pa0.cy() - 799).abs() <= 2, "PA0={pa0:?}");
    assert!((pa15.cx() - 1695).abs() <= 2 && (pa15.cy() - 762).abs() <= 2, "PA15={pa15:?}");
    assert!((pa10.cx() - 1447).abs() <= 2 && (pa10.cy() - 435).abs() <= 2, "PA10={pa10:?}");
    for pkg in ["UFQFPN20", "UFQFPN48", "VFQFPN68", "UQFN32", "VQFPN68"] {
        assert!(is_qfn(pkg), "{pkg}");
    }
    for pkg in ["LQFP144", "TFBGA240", "SO8N", "WLCSP64"] {
        assert!(!is_qfn(pkg), "{pkg}");
    }
}

/// Reproduces e918 on STM32G031J6M6 (SO8N): leg 1 opens 4 lists side by side (PC14, PB7, PB8, PB9). When the middle
/// pane is wide, CubeMX flips the 4 lists left so PC14 and the left edge of PB7 are clipped behind area[0].
/// pin_menu must anchor from the visible right edge, measure view from the real bottom border without scrolling the
/// canvas, and click PB7's GPIO_Output row.
#[test]
fn shared_leg_left_clipped_pin_menu_hits_pb7_without_zooming() {
    let chip = Chip {
        part: "STM32G031J6Mx".into(),
        package: "SO8N".into(),
        pins: vec![
            ("PC14-OSC32_IN (PC14)".into(), "1".into(), vec!["Reset_State".into(), "GPIO_Output".into()]),
            ("PB7".into(), "1".into(), vec!["Reset_State".into(), "ADC1_IN11".into(), "I2C1_SDA".into(), "LPTIM1_IN2".into(), "SPI2_MOSI".into(), "SYS_PVD_IN".into(), "TIM17_CH1N".into(), "USART1_RX".into(), "GPIO_Input".into(), "GPIO_Output".into(), "GPIO_Analog".into(), "EVENTOUT".into(), "GPIO_EXTI7".into()]),
            ("PB8".into(), "1".into(), vec!["Reset_State".into(), "GPIO_Output".into()]),
            ("PB9".into(), "1".into(), vec!["Reset_State".into(), "GPIO_Output".into()]),
        ],
        ..Default::default()
    };
    let popup_lists = vec![
        ("PC14-OSC32_IN (PC14)".into(), 1260, 114, vec!["Reset_State".into(), "RCC_OSC32_IN".into(), "GPIO_Input".into(), "GPIO_Output".into(), "GPIO_Analog".into(), "GPIO_EXTI14".into(), "EVENTOUT".into(), "TIM1_BK2".into()]),
        ("PB7".into(), 1462, 99, vec!["Reset_State".into(), "ADC1_IN11".into(), "I2C1_SDA".into(), "LPTIM1_IN2".into(), "SPI2_MOSI".into(), "SYS_PVD_IN".into(), "TIM17_CH1N".into(), "USART1_RX".into(), "GPIO_Input".into(), "GPIO_Output".into(), "GPIO_Analog".into(), "EVENTOUT".into(), "GPIO_EXTI7".into()]),
        ("PB8".into(), 1565, 98, vec!["Reset_State".into(); 9]),
        ("PB9".into(), 1667, 98, vec!["Reset_State".into(); 10]),
    ];
    // Case 1: Popup flipped left (x = 902..1411), clipped at area[0] = 1134; PB7 is partially visible [1134..1205].
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32G031J6Mx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1395, 533, 1629, 700]),
        popup_lists: popup_lists.clone(),
        popup_pos: (902, 553),
        pane_width: 700,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PB7", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PB7"));
    assert_eq!(w.scrolls, 0, "must not scroll/zoom the chip when the list fits");

    // Case 2: PC14 is completely behind the left splitter at area[0] = 1134; pin_menu narrows the pane and succeeds.
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32G031J6Mx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1395, 533, 1629, 700]),
        popup_lists: popup_lists.clone(),
        popup_pos: (902, 553),
        pane_width: 700,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PC14", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PC14-OSC32_IN (PC14)"));
    assert_eq!(w.scrolls, 0);

    // Case 3: Unclipped right-opening 4-list popup still hits PB7 cleanly.
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32G031J6Mx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1344, 528, 1591, 705]),
        popup_lists: popup_lists.clone(),
        popup_pos: (1361, 550),
        pane_width: 612,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PB7", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PB7"));
    assert_eq!(w.scrolls, 0);

    // Case 4: no more room can be made. A strip of 60 will do, one of 28 could be no more than the bar to scroll the list.
    for (strip, done) in [(60, Some(DONE)), (28, None)] {
        let mut w = Fake {
            title: "STM32CubeMX Untitled: STM32G031J6Mx".into(),
            chip: Some(chip.clone()),
            chip_rect: Some([1165, 533, 1399, 700]),
            popup_lists: popup_lists[1..2].to_vec(),
            popup_pos: (812 + strip - 101, 553),
            pane_width: 400,
            ..Fake::new()
        };
        let mut r = Runner::new(&mut w, Session::default());
        assert!(r.refresh().is_ok());
        assert_eq!(r.pin_menu("PB7", "GPIO_Output").ok(), done, "{strip}");
        assert_eq!(w.taken_pin.is_some(), done.is_some());
    }
}

/// Under heavy load CubeMX can take longer than 0.8s to open a pin list (sv-e925). open_pin_list must wait longer
/// without penalising fast PCs, and a list that opens after a timeout must be closed before the next click rather
/// than being mistaken for the next click's list or corrupting `before`.
#[test]
fn late_pin_list_waits_longer_and_clears_stale_late_popup() {
    let chip = Chip {
        part: "STM32H7S7L8Hx".into(),
        package: "TFBGA225".into(),
        pins: vec![("PA0".into(), "A1".into(), vec!["Reset_State".into(), "GPIO_Output".into()])],
        ..Default::default()
    };
    let popup_lists = vec![("PA0".into(), 1200, 110, vec!["Reset_State".into(), "GPIO_Output".into()])];

    // Case 1: Pin list opens at 1.4s (> old 0.8s timeout). Must succeed on the first click without retrying.
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H7S7L8Hx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1215, 283, 1853, 921]),
        popup_lists: popup_lists.clone(),
        popup_pos: (1250, 350),
        popup_delay: 1.4,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PA0", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PA0"));
    assert_eq!(w.popup_clicks, 1, "should succeed on the first click after waiting 1.4s");

    // Case 2: Attempt 0's list opens late at 3.05s (after the 3.0s timeout). Attempt 1 must close that late list
    // before clicking again (not treat it as attempt 1's list or leave it painted in `before`).
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H7S7L8Hx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1215, 283, 1853, 921]),
        popup_lists: popup_lists.clone(),
        popup_pos: (1250, 350),
        popup_first_delay: 3.05,
        popup_delay: 0.05,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PA0", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PA0"));
    assert_eq!(w.popup_clicks, 2, "must close late list from attempt 0 and click fresh on attempt 1");
    assert!(w.popup_closes >= 1, "must explicitly close the late-opening popup before attempt 1 clicks");

    // Case 3: Attempt 0's list opens even later (during attempt 1's pin_spot / Best fit, after close_pin_list ran).
    // The pre-click check must still catch and close it and recapture a clean `before` before clicking again.
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H7S7L8Hx".into(),
        chip: Some(chip),
        chip_rect: Some([1215, 283, 1853, 921]),
        popup_lists,
        popup_pos: (1250, 350),
        popup_first_delay: 3.22,
        popup_delay: 0.05,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert_eq!(r.pin_menu("PA0", "GPIO_Output").ok(), Some(DONE));
    assert_eq!(w.taken_pin.as_deref(), Some("PA0"));
    assert_eq!(w.popup_clicks, 2);
    assert!(w.popup_closes >= 1);
}

/// Reproduces bad-bn-1-e925 (STM32H743XIH6 / e960): a fully visible BGA chip ending at x=1887 (1px before area[2]=1888)
/// or x=1888 with white margin at x=1888 must NOT click Best fit; a genuinely right-clipped chip continuing past 1888 still must.
#[test]
fn fully_visible_bga_near_right_edge_does_not_click_best_fit() {
    let chip = Chip {
        part: "STM32H743XIHx".into(),
        package: "TFBGA240".into(),
        pins: vec![("PA0".into(), "A1".into(), vec!["GPIO_Output".into()]), ("PB7".into(), "A17".into(), vec!["GPIO_Output".into()])],
        ..Default::default()
    };
    let draw_bga = |l: i32, t: i32, r: i32, b: i32| {
        let mut rgb = vec![255; 1920 * 1080 * 3];
        for y in t..b {
            for x in l..r {
                let border = y == t || y == b - 1 || x == l || x == r - 1;
                let c = if border { [89, 89, 89] } else { [151, 154, 154] };
                let i = ((y * 1920 + x) * 3) as usize;
                rgb[i..i + 3].copy_from_slice(&c);
            }
        }
        rgb
    };
    // Case 1: Fully visible H743 at [1165, 241, 1887, 963] (ends 1px left of area[2]=1888) -> 0 Best fit clicks!
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H743XIHx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1165, 241, 1887, 963]),
        custom_rgb: Some(draw_bga(1165, 241, 1887, 963)),
        pane_width: 752,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert!(r.pin_spot("PA0", false).is_ok());
    assert!(r.pin_spot("PB7", false).is_ok());
    assert_eq!(w.best_fit_clicks, 0, "fully visible chip at x=1887 must not trigger Best fit");

    // Case 2: Fully visible chip ending right at x=1888 (border at 1887, pure white at x=1888) -> 0 Best fit clicks!
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H743XIHx".into(),
        chip: Some(chip.clone()),
        chip_rect: Some([1166, 241, 1888, 963]),
        custom_rgb: Some(draw_bga(1166, 241, 1888, 963)),
        pane_width: 752,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert!(r.pin_spot("PA0", false).is_ok());
    assert_eq!(w.best_fit_clicks, 0, "fully visible chip with white pixel at area[2]=1888 must not trigger Best fit");

    // Case 3: Genuinely right-clipped BGA continuing past area[2]=1888 (to x=1894) -> MUST trigger Best fit!
    let mut w = Fake {
        title: "STM32CubeMX Untitled: STM32H743XIHx".into(),
        chip: Some(chip),
        chip_rect: Some([1200, 241, 1894, 963]),
        custom_rgb: Some(draw_bga(1200, 241, 1894, 963)),
        pane_width: 752,
        ..Fake::new()
    };
    let mut r = Runner::new(&mut w, Session::default());
    assert!(r.refresh().is_ok());
    assert!(r.pin_spot("PA0", false).is_ok());
    assert_eq!(w.best_fit_clicks, 1, "genuinely right-clipped chip past 1888 must trigger Best fit");
}

#[test]
fn a_label_never_goes_to_the_pin_that_was_selected_before() {
    let mut w = Fake { page: "GPIO".into(), pin: "PA3", ..Fake::new() };
    w.pins = (0..40).map(|i| -> &'static str { format!("P{}{}", ["A", "B", "C"][i / 16], i % 16).leak() }).collect();
    w.set.insert("GPIO.PA3".into(), "KEEP".into());
    w.lose = vec!["PB12"];
    let mut r = Runner::new(&mut w, Session::default());
    r.main.rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // the first click does not select the row, so nothing may be typed
    let Err(Stop::Fail(why)) = r.set_gpio("PB12", "label", "NEW") else { panic!() };
    assert!(why == "PB12 could not be selected in its table.", "{why}");
    assert_eq!((r.w.get("GPIO", "PA3").as_str(), r.w.get("GPIO", "PB12").as_str()), ("KEEP", ""));
    // out of view at both ends of the list
    for pin in ["PB12", "PC7", "PA0"] {
        assert_eq!(r.set_gpio(pin, "label", "NEW").ok(), Some(DONE), "{pin}");
        assert_eq!((r.w.get("GPIO", "PA3").as_str(), r.w.get("GPIO", pin).as_str()), ("KEEP", "NEW"));
    }
}

#[test]
fn a_dma_request_out_of_view_is_scrolled_to_and_never_added_twice() {
    let mut w = Fake { page: "TIM2".into(), dma: true, pin: "REQ0", ..Fake::new() };
    w.pins = (0..20).map(|i| -> &'static str { format!("REQ{i}").leak() }).collect();
    let mut r = Runner::new(&mut w, Session::default());
    r.main.rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // the row and its form are both out of view
    assert_eq!(r.set_dma("REQ18", "Mode", "Circular").ok(), Some(DONE));
    assert_eq!((r.w.get("TIM2", "REQ0").as_str(), r.w.get("TIM2", "REQ18").as_str()), ("", "Circular"));
    // a column on the right, and then the names again
    assert_eq!(r.set_dma("REQ18", "Priority", "High").ok(), Some(DONE));
    assert_eq!((r.w.priority("REQ18").as_str(), r.w.priority("REQ0").as_str(), r.w.side), ("High", "Low", true));
    assert_eq!(r.set_dma("REQ2", "Mode", "Circular").ok(), Some(DONE));
    // a setting that the form was scrolled past has its place over the table
    r.w.more = vec![El { states: vec!["enabled".into(), "hidden".into()], ..el("combo box", "Direction", "Normal", [350, 210, 100, 20]) }];
    r.seen.clear();
    assert_eq!(r.set_dma("REQ2", "Direction", "Normal").ok(), Some(SAME));
    r.w.more.clear();
    // now the form is in view, and the Add button is not
    assert_eq!(r.add_dma("TIM2", "NEW").ok(), Some(DONE));
    assert_eq!((r.w.pins.len(), r.w.pins[20]), (21, "NEW"));
    // a row that cannot be shown is there all the same
    (r.w.stuck, r.w.pins_up) = (true, 0);
    r.seen.clear();
    assert_eq!((r.add_dma("TIM2", "NEW").ok(), r.w.pins.len()), (Some(SAME), 21));
    assert!(matches!(r.set_dma("NEW", "Mode", "Circular"), Err(Stop::Fail(why)) if why.contains("could not be scrolled into view")));
}

/// The form of a DMA request that is scrolled up has its place behind the Mode pane.
#[test]
fn a_hidden_control_is_none_of_the_mode_pane() {
    let mut w = Fake { page: "SPI1".into(), ..Fake::new() };
    w.more = vec![el("combo box", "Mode", "Normal", [600, 300, 100, 20])];
    w.more[0].states.push("hidden".into());
    w.more.push(El { rect: Rect { x: 1100, y: 900, width: 100, height: 20 }, name: "Far".into(), ..w.more[0].clone() });
    let mut r = Runner::new(&mut w, Session::default());
    r.main.rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    assert!(r.in_mode().is_ok_and(|all| all.iter().filter(|e| e.name == "Mode").count() == 1));
    // a click by hand would hit what is there now
    assert!(crate::target(&mut *r.w, &Session::default(), "Far").is_err_and(|e| e.contains("not in view")));
    // one to the right of its pane is brought back
    assert!(r.reveal("combo box", None, &mut |_, e| Ok(e.name == "Far")).is_ok_and(|e| e.is_some_and(|e| e.rect.x == 600)));
    assert!(crate::target(&mut *r.w, &Session::default(), "Far").is_ok());
}

/// FREERTOS has two buttons 'Add', one under the list of tasks and one under that of queues.
#[test]
fn of_two_buttons_with_one_name_the_right_one_is_clicked_or_none() {
    let mut w = Fake { page: "FREERTOS".into(), ..Fake::new() };
    let add = |y, state: &str| El { states: vec!["enabled".into(), state.into()], ..el("push button", "Add", "", [600, y, 60, 20]) };
    w.more = vec![add(700, "showing"), add(1200, "hidden")];
    let s = Session { elements: w.more.clone(), ..Default::default() };
    assert!(crate::target(&mut w, &s, "1").is_ok_and(|e| e.rect.y == 700));
    assert!(crate::target(&mut w, &s, "2").is_err_and(|e| e.contains("not in view")));
    assert!(crate::target(&mut w, &s, "Add").is_err_and(|e| e.contains("2 times")));
    let mut r = Runner::new(&mut w, Session::default());
    r.main.rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // the click on Add is made, once it is in view; there is no dialog in this small CubeMX
    let queue = parse_plan("queue rx; size=4").unwrap().remove(0);
    assert!(matches!(r.rtos_item(1, "Queue Name", &queue), Err(Stop::Fail(why)) if why == "The Queue dialog did not open."));
    assert_eq!(r.w.pins, ["Select"]);
}

/// Plans made at random from lines with and without a group. What counts as done is there at the end, and what a line with a
/// group puts somewhere stays there or is said to be not done. A crash changes neither the project nor the answer. When the
/// project has to be opened again, a setting that is different has a line that is not done.
/// More of them: `PLANS=300 SEED=1000 cargo test --release random_plans`.
#[test]
fn random_plans_lose_nothing_and_end_the_same_after_a_crash() {
    let own = own_folder();
    let number = |name: &str, new: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(new);
    let fmc: &[(&str, &[&str])] = &[("Chip Select", &["NE1", "NE2", "Disable"]), ("Chip Select", &["NE1", "NE2"]), ("Data", &["8 bits", "16 bits"]), ("Data", &["16 bits"]), ("Wait", &["Asynchronous", "Disable"]), ("Lines", &["4 bits", "5 bits"]), ("Late", &["9", "7"])];
    let sai: &[(&str, &[&str])] = &[("Mode", &["Master", "Slave", "Disable"]), ("Mode", &["Master", "Slave"]), ("Basic", &["on", "off"]), ("Basic", &["on"]), ("Data Size", &["16", "8"])];
    let mut wrong = vec![];
    for seed in number("SEED", 0)..number("SEED", 0) + number("PLANS", 10) {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678;
        let mut dice = |n: usize| {
            for (left, by) in [(true, 13), (false, 7), (true, 17)] {
                x ^= if left { x << by } else { x >> by };
            }
            (x >> 33) as usize % n
        };
        let (page, settings, groups) = if seed % 3 == 2 { ("SAI1", sai, ["", "", "SAI A > ", "SAI B > "]) } else { ("FMC", fmc, ["", "", "Bank 1 > ", "Bank 2 > "]) };
        let mut lines = |n: usize| {
            let mut one = || {
                let (key, vals) = settings[dice(settings.len())];
                format!("{}{key}={}", if ["Late", "Data Size"].contains(&key) { "" } else { groups[dice(4)] }, vals[dice(vals.len())])
            };
            (0..n).map(|i| format!("{page}: {}{}\n", one(), if i % 3 == 1 { format!("; {}", one()) } else { String::new() })).collect::<String>()
        };
        let (first, second) = (format!("new STM32F429ZIT6\n{}", lines(seed as usize % 4)), lines(2 + seed as usize % 5));
        // CubeMX can have a tab with the name of a group, and leave a value out of the first save
        let tab = El { states: vec!["enabled".into(), "showing".into()], ..el("page tab", if page == "FMC" { "Bank 1" } else { "SAI A" }, "", [600, 505, 90, 20]) };
        let (more, forgets) = (if seed % 4 == 1 { vec![tab] } else { vec![] }, u32::from(seed % 5 < 2));
        // as it is, with a crash at an action (0: before the plan begins), or CubeMX loses track there. `cut`: in many calls
        let run = |crash: Option<usize>, lost: Option<usize>, cut: bool| {
            let _ = std::fs::remove_dir_all(&own.0); // what one run has learned must not reach the next one
            std::fs::create_dir_all(&own.0).unwrap();
            let chip = Some(Chip { ips: vec![(page.into(), "x".into())], ..Default::default() });
            let (mut w, mut s) = (Fake { divider: 330, chip, more: more.clone(), forgets, ..Fake::new() }, Session::default());
            send(&mut w, &mut s, &first);
            let begun = w.acts;
            w.crash_at = crash.map(|at| begun + at).into_iter().collect();
            w.lose_at = lost.map_or(0, |at| begun + at);
            w.health = (crash == Some(0)).then_some(Health::Gone);
            let plan = format!("{second}SPI1: Data Size=16\nsave {}", own.0.join("a/a.ioc").display());
            let (mut text, mut calls) = (plan.as_str(), 0);
            let v = loop {
                calls += 1;
                assert!(calls < 200, "no end: seed {seed}\n{first}--\n{second}");
                let mut r = Runner::new(&mut w, std::mem::take(&mut s));
                let end = r.run(text, if cut { 0.01 } else { 1000.0 });
                let v = r.answer(end, 1.0);
                s = r.s;
                if v["status"] != "not_finished" {
                    break v;
                }
                text = "continue";
            };
            let state: BTreeSet<String> = SETTINGS.iter().filter(|s| s.0 == page).map(|s| format!("{}={}", s.1, w.get(page, s.1))).collect();
            let left: BTreeSet<String> = v["not_done"].as_array().into_iter().flatten().filter_map(|n| n["step"].as_str()).map(String::from).collect();
            let bad = |n: &u64| s.judged.get(n).is_some_and(|why| !why.is_empty()) || s.failed.iter().any(|f| !f.old && f.redo.id == *n);
            let done = check::each(&s.all).into_iter().filter(|l| l.kind == "set" && l.id >= s.first && l.target == page && !bad(&l.id));
            let done: BTreeMap<String, String> = done.map(|l| l.opts[0].clone()).filter(|(k, _)| SETTINGS.iter().any(|s| s.0 == page && s.1 == k)).collect();
            let shown = |v: &str| if v == "on" { "true".into() } else if v == "off" { "false".into() } else { v.to_string() };
            let done: BTreeSet<String> = done.into_iter().map(|(k, v)| format!("{k}={}", shown(&v))).collect();
            let untrue: Vec<String> = done.difference(&state).cloned().collect();
            (untrue, done, w.acts - begun, state, left, v)
        };
        let (untrue, _, acts, state, left, v) = run(None, None, false);
        let mut last = BTreeMap::new();
        for (key, val) in second.lines().flat_map(|l| l.split_once(": ").unwrap().1.split("; ")).filter(|o| o.contains('>')).filter_map(|o| o.split_once('=')) {
            last.insert(key, (format!("{key}={}", if val == "on" { "true" } else { val }), format!("{page}: {key}={val}")));
        }
        let mut note = |what: String, more: &Value| wrong.push(format!("seed {seed}: {what}\n{first}--\n{second}--\n{state:?}\n{left:?}\n{v:#}\n{more:#}"));
        let gone = |state: &BTreeSet<String>, left: &BTreeSet<String>| last.values().find(|(wanted, line)| !is_off(line.rsplit_once('=').unwrap().1) && !state.contains(wanted) && !left.contains(line)).cloned();
        if let Some((line, _)) = gone(&state, &left) {
            note(format!("{line} is lost"), &Value::Null);
        }
        if !untrue.is_empty() {
            note(format!("not there although it counts as done: {untrue:?}"), &Value::Null);
        }
        for (at, cut) in [(None, true), (Some(1 + dice(acts)), true), (Some(1 + dice(acts)), false), (Some(1 + dice(acts)), false)] {
            let (untrue, done, _, state2, left2, v2) = run(None, at, cut);
            let taken: Vec<String> = v2["steps"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).filter(|l| l.starts_with("ok: ")).map(String::from).collect();
            let said = |setting: &&String| {
                let (group, name) = setting.split_once('=').unwrap().0.rsplit_once(" > ").unwrap_or_default();
                // the answers of the calls before are not looked at
                cut && done.contains(*setting) || left2.iter().any(|l| l.contains(name)) || taken.iter().any(|l| l.contains(&format!("'{group}'")))
            };
            if let Some(what) = gone(&state2, &left2).map(|(line, _)| line).or(state2.difference(&state).find(|s| !said(s)).cloned()).or(untrue.first().cloned()) {
                note(format!("{what} when it loses track at {at:?}, cut {cut}: {state2:?} {left2:?}"), &v2);
            }
        }
        for crash in [0, 1 + dice(acts), 1 + dice(acts)] {
            let (untrue, _, _, state2, left2, v2) = run(Some(crash), None, false);
            if (&state2, &left2) != (&state, &left) || !untrue.is_empty() {
                note(format!("other after a crash at {crash}: {state2:?} {left2:?} {untrue:?}"), &v2);
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.iter().take(6).cloned().collect::<Vec<_>>().join("\n=====\n"));
}
