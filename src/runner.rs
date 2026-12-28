//! Does a plan in the CubeMX window. Every line is a real click or key in the window and is read back
//! afterwards. A line that already holds is `already_set`, so the same plan can be sent again.
//!
//! What fails is tried again: at once, then after leaving and opening the page again, then after the rest of the
//! plan, then after opening the saved project again. When CubeMX itself stops, it is started again.

use crate::{
    check::{self, Names, Verdict},
    compile::{self, Built},
    learn::{self, Rule, Taught},
    mx::{Act, Cell, Chip, El, Health, Picture, Rect, Snap, Win, World, first},
    re,
    session::{self, Ask, Entry, Failed, Run, Session},
    text::{Ioc, Step, best, context_of, covers_exti, dma_settings, exti_wanted, feeds, gpdma_settings, gpio_words, ioc_lines, is_off, is_on, is_sw_dma, list, mhz, norm, parse_plan, pin_function, pll_dividers, q, same_value, tick, whole_numbers},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

pub enum Stop {
    /// The step could not be done; says why and what was on offer.
    Fail(String),
    /// The user used the CubeMX window in the middle of a step: do the step again.
    Interrupted,
    /// The user keeps using it.
    Busy,
    /// A question for the user is open (`Session::pending`).
    Ask,
    /// The time of this command is over while CubeMX still works.
    Later,
    Gone(Health),
}

pub type R<T = ()> = Result<T, Stop>;
type Status = &'static str;

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Fail(why)
    }
}

fn fail<T>(why: impl Into<String>) -> R<T> {
    Err(Stop::Fail(why.into()))
}

const DONE: Status = "applied";
const SAME: Status = "already_set";
const BAD: Status = "not_applied";

/// The rank of a pin that is only looked at after the modes, see `one_place`.
const PLACED: f64 = 3.3;
/// How often a line is tried.
const TRIES: u32 = 3;
const RESTARTS: u32 = 2;
/// A window that has not reacted for so long hangs.
const PATIENCE: f64 = 180.0;

/// CubeMX 6 fills pins with exactly these: free, power, assigned, reset or boot.
// free and fixed pins, then those with a function: in use, not in use yet, and of a peripheral that is off
const PIN_COLOURS: [[u8; 3]; 5] = [[185, 196, 202], [255, 246, 204], [0, 204, 68], [187, 204, 0], [255, 211, 0]];
const NO_DRIVE: &str = "Project Manager Settings";
/// The page has nothing with this name.
const ABSENT: &str = " has no setting ";
/// The page is in CubeMX's own list and does not open.
const NO_PAGE: &str = "CubeMX does not open its page";
/// The window that asks for a project file.
const CHOOSER: &str = "Load Project";
/// Steps that bring their own project.
const STARTS: [&str; 3] = ["new", "open", "reopen"];
/// The tabs of every project.
const TOPS: [&str; 3] = ["Pinout & Configuration", "Clock Configuration", "Project Manager"];
const NO_SOLVER: &[(&str, &str)] = &[("automatic clock issues solver", "No")]; // it would change the sources the plan asks for
/// CubeMX starts a 44 MB download of its catalogue for each new project. Declining it opens the chip list at once.
const REFRESH: &[(&str, &str)] = &[("Download selected Files", "cancel"), ("Error during Data Refresh", "ok"), ("Problem during Download and/or Unzip of selected Files", "ok")];

const PARAMETER_ERROR: &str = "Parameter Error";
/// It depends on the other values and on the clock, so it is tried again after them.
const REFUSED: &str = "CubeMX does not take this value";

/// A second try cannot help.
const UNCLEAR: &str = "matches several controls";
/// So much of a list of a pin must be in view: its middle is then left of the bar to scroll it, which is grey like the
/// function that is chosen.
const STRIP: i32 = 44;
const MADE: &str = "The chip and its security are chosen when a project is made";

fn hopeless(why: &str) -> bool {
    !why.starts_with(REFUSED) && re!(
        r"does not open its page|not one clear|fits several rows|tab for each channel|cannot be |Pages: \[|chip has no pin|has no context|No PLL1 dividers|is not an input of|Unknown clock option|matches several|is a tick box|is another project|are chosen when a project is made|already has its own file|always saves as|is read-only now|marks a value as wrong|\d errors, \d|Not compiled|Not generated|Not saved|A lesson|a lesson|is not in the chip list|did not finish within|cannot be clicked by position|File not found|kept the previous project open|has TrustZone (?:on|off), not|not a new .* project"
    )
    .is_match(why)
}

/// No use to try it again at once, but the rest of the plan can bring it: the interrupt of a peripheral that was not on yet.
fn waits(why: &str) -> bool {
    re!(r"not one clear|is read-only now").is_match(why)
}

/// CubeMX itself may have lost track.
fn lost_track(why: &str) -> bool {
    re!(r"does not open its page|not on screen|red box|pink cross|could not be scrolled|No list opened|(?:is|shows|still) 0 (?:instead|MHz)").is_match(why)
}

fn pin_of(name: &str) -> &str {
    re!(r"^P[A-Z]\d+(?:_C\b)?").find(name).map_or(name, |m| m.as_str()) // PC2 and PC2_C of an H7 are two pins
}

fn number(text: &str) -> Option<f64> {
    re!(r"\d+(?:\.\d+)?").find(text)?.as_str().parse().ok()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Receipt {
    pub step: String,
    pub status: Status,
    pub message: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Round {
    First,
    OneSetting,
    Line,
}

pub struct Runner<'a, W: World> {
    pub w: &'a mut W,
    pub s: Session,
    pub receipts: Vec<Receipt>,
    /// Heads of sections with nothing in them, so that they are opened once only.
    empty: BTreeSet<String>,
    built: Option<Built>,
    learned_now: Vec<String>,
    busy: bool,
    /// ST's files rule out lines of this plan.
    refused: bool,
    /// What compiles but will hardly work.
    doubts: Vec<String>,
    steps: Vec<Step>,
    target: String,
    round: Round,
    defer_mode: bool,
    fit: Fit, // of the control that mode_control found last
    at: u64, // the number of the setting at work
    named: Option<(String, &'static str)>, // `Group > Name` of a setting that has a twin, and why that one
    main: Win,
    nvic: String,
    widened: bool,
    seen: Vec<(String, bool, f64, Rc<Snap>)>,
    chip: Option<Chip>,
    chip_box: Option<(String, [i32; 4], bool, [i32; 4])>,
    /// True after a pin click timed out without opening its list, so a late list is checked and closed before the next click.
    late_pin: bool,
    mark: f64,
    /// Until when this command may take.
    end: f64,
    saved: bool,
    spoiled: bool,
    /// `Session::ioc` was compared with what CubeMX itself says about the open project.
    sure: bool,
    /// The plan is on its way, or goes on: another project than ours is a mistake then.
    going: bool,
    /// The window that asks for a project file is ours.
    opening: bool,
    /// The part whose new project loads now: its chip was chosen and Start Project pressed.
    starting: String,
    /// The project that was open right before Start Project was pressed (title, FindPeripheralComboBox identity).
    starting_old: Option<(String, Option<String>)>,
    /// Until when it makes no sense to look for the way back to the project again.
    stuck: f64,
    doing: String,
    signed: f64,
}

impl<'a, W: World> Runner<'a, W> {
    pub fn new(w: &'a mut W, s: Session) -> Self {
        Runner {
            w,
            s,
            receipts: vec![],
            empty: BTreeSet::new(),
            built: None,
            learned_now: vec![],
            busy: false,
            refused: false,
            doubts: vec![],
            steps: vec![],
            target: String::new(),
            round: Round::First,
            defer_mode: false,
            fit: Fit::Sure,
            at: 0,
            named: None,
            main: Win::default(),
            nvic: String::new(),
            widened: false,
            seen: vec![],
            chip: None,
            chip_box: None,
            late_pin: false,
            mark: 0.0,
            end: 0.0,
            saved: false,
            spoiled: false,
            sure: false,
            going: false,
            opening: false,
            starting: String::new(),
            starting_old: None,
            stuck: 0.0,
            doing: String::new(),
            signed: 0.0,
        }
    }

    // ---- looking ----------------------------------------------------------------------------------------

    fn look(&mut self, title: &str, tables: bool) -> R<Rc<Snap>> {
        let now = self.w.now();
        if let Some((.., snap)) = self.seen.iter().find(|(t, b, at, _)| t == title && (*b || !tables) && now - at < 0.15) {
            return Ok(snap.clone()); // nothing was clicked, typed or waited for since
        }
        self.keep_sign();
        loop {
            if let Some(snap) = self.w.snap(title, tables) {
                let snap = Rc::new(snap);
                self.seen.retain(|(t, b, ..)| t != title || (*b && !tables));
                self.seen.push((title.into(), tables, self.w.now(), snap.clone()));
                return Ok(snap);
            }
            self.still_there(now)?;
            if self.w.now() - now > PATIENCE {
                return Err(Stop::Gone(Health::Stuck)); // the program answers, but its window cannot be read
            }
            self.w.sleep(0.3);
        }
    }

    /// Only the open windows, without walking the component tree.
    fn look_windows(&mut self, probe: &str) -> R<Snap> {
        let now = self.w.now();
        self.keep_sign();
        loop {
            if let Some(snap) = self.w.windows(probe) {
                return Ok(snap);
            }
            self.still_there(now)?;
            if self.w.now() - now > PATIENCE {
                return Err(Stop::Gone(Health::Stuck));
            }
            self.w.sleep(0.3);
        }
    }

    /// Is CubeMX running, and has it reacted since `since`?
    fn still_there(&mut self, since: f64) -> R {
        match self.w.health() {
            h @ (Health::Gone | Health::Closed) => Err(Stop::Gone(h)),
            Health::Stuck if (self.w.now() - since).max(self.w.silent()) > PATIENCE => Err(Stop::Gone(Health::Stuck)),
            _ => Ok(()),
        }
    }

    fn all(&mut self, title: &str, want: impl Fn(&El) -> bool) -> R<Vec<El>> {
        Ok(self.look(title, false)?.elements.iter().filter(|e| want(e)).cloned().collect())
    }

    fn els(&mut self, roles: &[&str]) -> R<Vec<El>> {
        self.all("", |e| roles.contains(&e.role.as_str()))
    }

    fn named(&mut self, role: &str, name: &str) -> R<Vec<El>> {
        self.all("", |e| e.role == role && norm(&e.name) == norm(name))
    }

    fn wait<T>(&mut self, seconds: f64, mut test: impl FnMut(&mut Self) -> R<Option<T>>) -> R<Option<T>> {
        let end = self.w.now() + seconds;
        loop {
            let got = test(self)?;
            if got.is_some() || self.w.now() > end {
                return Ok(got);
            }
            self.w.sleep(0.03);
            self.seen.clear();
        }
    }

    fn until(&mut self, seconds: f64, mut test: impl FnMut(&mut Self) -> R<bool>) -> R<bool> {
        Ok(self.wait(seconds, |r| Ok(test(r)?.then_some(())))?.is_some())
    }

    /// Tell the user in the CubeMX window what is being done.
    fn sign(&mut self, doing: &str, seconds: u32) {
        (self.doing, self.signed) = (doing.chars().take(110).collect(), self.w.now());
        self.w.sign(&format!("AI is working here:  {}", self.doing), false, seconds);
    }

    /// The sign goes out by itself after a while; in a long step it has to stay.
    fn keep_sign(&mut self) {
        if self.w.now() - self.signed > 5.0 && !self.doing.is_empty() {
            let doing = self.doing.clone();
            self.sign(&doing, 15);
        }
    }

    fn settle(&mut self, pause: f64) -> R {
        self.keep_sign();
        self.w.sleep(pause);
        let since = self.w.now();
        while !self.w.idle(10.0) {
            self.still_there(since)?;
        }
        self.seen.clear();
        Ok(())
    }

    // ---- acting -----------------------------------------------------------------------------------------

    fn act(&mut self, act: Act) -> R {
        self.seen.clear();
        match self.w.act(&act) {
            Ok(()) => Ok(()),
            Err(why) if why == "user" => {
                self.step_aside()?;
                Err(Stop::Interrupted)
            }
            Err(why) => {
                let now = self.w.now();
                self.still_there(now)?;
                fail(why)
            }
        }
    }

    /// The user clicked or typed in the CubeMX window: wait until they are done with it.
    fn step_aside(&mut self) -> R {
        self.w.sign("Your turn: the AI goes on when you have not used this window for 2 seconds", true, 40);
        let end = self.w.now() + 30.0;
        while self.w.user_idle() < 2.0 {
            if self.w.now() > end {
                return Err(Stop::Busy);
            }
            self.w.sleep(0.1);
        }
        // they may have opened another project: then the next command goes back to ours
        self.sure = false;
        self.chip_box = None;
        let was = std::mem::take(&mut self.s.title);
        self.refresh()?;
        if !was.is_empty() && was != self.s.title && self.starting.is_empty() {
            self.s.title = was;
            return Err(Stop::Busy);
        }
        Ok(())
    }

    fn click_at(&mut self, x: i32, y: i32, clicks: u32) -> R {
        self.act(Act::Click { x, y, clicks, right: false })
    }

    fn click(&mut self, e: &El) -> R {
        self.click_at(e.rect.cx(), e.rect.cy(), 1)
    }

    fn keys(&mut self, combo: &str) -> R {
        self.act(Act::Keys(combo.into()))
    }

    fn write(&mut self, text: &str) -> R {
        self.act(Act::Type(text.into()))
    }

    /// Replace what is in the field that has the cursor.
    fn overwrite(&mut self, text: &str) -> R {
        self.keys("ctrl+a")?;
        self.write(text)
    }

    fn scroll(&mut self, x: i32, y: i32, ticks: i32) -> R {
        self.act(Act::Scroll { x, y, ticks })
    }

    /// Scroll straight to a place. When the helper finds nothing there, the wheel is left.
    fn show(&mut self, act: Act) -> R {
        match self.act(act) {
            Err(Stop::Fail(_)) => Ok(()),
            other => other,
        }
    }

    fn type_into(&mut self, e: &El, text: &str) -> R {
        self.click(e)?;
        self.overwrite(text)?;
        self.keys("enter")
    }

    /// Open a drop-down and choose. Long lists are scrolled straight to the item.
    fn pick(&mut self, opener: &El, wanted: &str, opened: bool) -> R<String> {
        let mut items = if opened { self.els(&["list item"])? } else { vec![] };
        for _ in 0..2 {
            // in some tables the first click only selects the row
            if items.is_empty() {
                self.click(opener)?;
                items = self.wait(0.4, |r| Ok(Some(r.els(&["list item"])?).filter(|i| !i.is_empty())))?.unwrap_or_default();
            }
        }
        if items.is_empty() {
            return fail(format!("No list opened for {}; it may be greyed out.", q(first(&[&opener.row_label, &opener.name]))));
        }
        let mut names: Vec<(i32, String)> = vec![];
        let (mut way, mut counting) = (-1, true);
        for _ in 0..60 {
            for i in &items {
                if !names.iter().any(|(row, _)| *row == i.row) {
                    names.push((i.row, i.name.clone()));
                }
            }
            if let Some(at) = items.iter().find(|i| norm(&i.name) == norm(wanted)) {
                let at = at.clone();
                self.click(&at)?;
                return Ok(at.name);
            }
            let (from, to, mid) = (items[0].clone(), items[items.len() - 1].clone(), items[items.len() / 2].clone());
            let mut ticks = 2;
            if counting
                && let (Some(w), Some(a), Some(b), Some(m)) = (number(wanted), number(&from.name), number(&to.name), number(&mid.name))
                && a != b
            {
                let rows = (w - m) / ((b - a) / (to.row - from.row).max(1) as f64);
                (way, ticks) = (if rows > 0.0 { 1 } else { -1 }, ((rows.abs() / 3.0).round() as i32).clamp(1, 40));
            }
            self.scroll(mid.rect.cx(), mid.rect.cy(), way * ticks)?;
            items = self.els(&["list item"])?;
            if items.is_empty() {
                break;
            }
            if items[0].row == from.row && !items.iter().any(|i| norm(&i.name) == norm(wanted)) {
                // an end of the list; when it did not count after all, walk it once from the top
                if way > 0 {
                    break;
                }
                (way, counting) = (1, false);
            }
        }
        names.sort();
        let names: Vec<String> = names.into_iter().map(|(_, n)| n).collect();
        let choice = match best(&names, wanted) {
            Ok(i) => names[i].clone(),
            Err(why) => {
                self.keys("esc")?;
                return fail(why);
            }
        };
        if norm(&choice) == norm(wanted) {
            return fail(format!("{} is in the list but could not be reached.", q(&choice)));
        }
        self.pick(opener, &choice, true)
    }

    fn pick_of(&mut self, e: &El, wanted: &str) -> R<String> {
        let choice = if e.items.is_empty() { wanted.to_string() } else { e.items[best(&e.items, wanted)?].clone() };
        self.pick(e, &choice, false)
    }

    // ---- dialogs ----------------------------------------------------------------------------------------

    fn dialogs(&mut self) -> R<Vec<String>> {
        let now = self.w.now();
        if let Some((.., snap)) = self.seen.iter().find(|(t, _, at, _)| t.is_empty() && now - at < 0.15) {
            return Ok(snap.dialogs().iter().map(|d| d.title.clone()).collect());
        }
        Ok(self.look_windows("")?.dialogs().iter().map(|d| d.title.clone()).collect())
    }

    /// Texts and buttons of a dialog; nothing when it has just closed. The helper shows another window then.
    fn read_dialog(&mut self, title: &str) -> R<(String, Vec<El>)> {
        let snap = self.look(title, false)?;
        let els = if snap.dialogs().iter().any(|d| d.title == title) { snap.elements.clone() } else { vec![] };
        let text: Vec<String> = els.iter().filter(|e| ["label", "text"].contains(&e.role.as_str())).map(|e| plain(first(&[&e.name, &e.value]))).filter(|t| !t.is_empty()).collect();
        Ok((text.join(" | "), els))
    }

    /// Let progress bars finish, answer what the plan already answers; anything else is a question for the user.
    fn guard(&mut self, answers: &[(&str, &str)]) -> R {
        self.guard_for(answers, 30.0, false)
    }

    /// Right after a value was entered: the window PARAMETER_ERROR is no question then, but the reason why CubeMX does
    /// not take it. CubeMX may take it when the clock is set.
    fn guard_value(&mut self) -> R {
        self.guard_for(&[], 30.0, true)
    }

    fn guard_for(&mut self, answers: &[(&str, &str)], seconds: f64, entered: bool) -> R {
        let end = self.w.now() + seconds;
        let mut refused = String::new();
        loop {
            self.seen.clear();
            let ours = |r: &Self, t: &str| t.starts_with("New Project") || r.opening && t == CHOOSER;
            let Some(title) = self.dialogs()?.into_iter().rfind(|t| !ours(self, t)) else {
                return if refused.is_empty() { Ok(()) } else { fail(refused) };
            };
            let (text, els) = self.read_dialog(&title)?;
            let whole = format!("{title} | {text}");
            let flat = whole.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            let buttons: Vec<&El> = els.iter().filter(|e| e.role == "push button" && !e.name.is_empty() && e.is("enabled")).collect();
            let names: Vec<String> = buttons.iter().map(|b| b.name.clone()).collect();
            let ready = asks(&els);
            let mut wanted = answers.iter().find(|(p, _)| flat.contains(&p.to_lowercase())).map_or(String::new(), |(_, a)| a.to_string());
            if entered && title == PARAMETER_ERROR && names == ["OK"] && self.w.now() < end {
                let ok = buttons[0].clone();
                self.click(&ok)?;
                self.until(0.15, |r| Ok(!r.dialogs()?.iter().any(|t| t == &title)))?;
                if refused.is_empty() {
                    refused = format!("{REFUSED}: {text}"); // more may follow, about other values
                }
                continue;
            }
            if !title.is_empty() && (ready || !wanted.is_empty()) {
                if wanted.is_empty() && generated(&flat, &names) {
                    wanted = "close".into(); // it only says that the code is there
                }
                // the folder of the last project is gone, such as one on a USB stick: said when Project Manager is left, and at times by itself
                if wanted.is_empty() && title == NO_DRIVE && flat.contains("project location path is invalid") {
                    wanted = "ok".into();
                }
                if wanted.is_empty() && !text.trim().is_empty() && is_notice(&whole, &els, &names) {
                    wanted = names[0].clone();
                    self.receipts.push(Receipt { step: format!("CubeMX said: {}", whole.chars().take(300).collect::<String>()), status: "ok", message: String::new() });
                }
                if wanted.is_empty() {
                    let ioc = self.project_path(&text);
                    wanted = session::practice_answer(self.s.practice, &whole, &names, &ioc);
                    if !wanted.is_empty() {
                        let subject: String = whole.chars().take(200).collect();
                        self.receipts.push(Receipt { step: format!("{subject}: {wanted} (practice choice of the AI)"), status: "ok", message: String::new() });
                        if Path::new(&ioc).is_file() {
                            session::record(&ioc, &format!("practice::{subject}"), &subject, &wanted, "ai_practice", "");
                        } else {
                            self.s.choices.push((subject, wanted.clone())); // written when the project has its file
                        }
                    }
                }
                if let Some(hit) = buttons.iter().find(|b| norm(&b.name) == norm(&wanted)) {
                    let hit = (*hit).clone();
                    self.click(&hit)?;
                    self.until(0.15, |r| Ok(!r.dialogs()?.iter().any(|t| t == &title)))?;
                    continue;
                }
                if ready {
                    self.ask_dialog(&title, &text, &els)?;
                    continue;
                }
            }
            if self.w.now() > end {
                return fail(format!("Still waiting for CubeMX after {seconds:.0} s: {title} {}", text.chars().take(200).collect::<String>()));
            }
            self.w.sleep(0.05);
        }
    }

    /// The question that this dialog is.
    fn ask_of(&mut self, title: &str, text: &str, els: &[El]) -> Ask {
        let of = |role: &str| els.iter().filter(|e| e.role == role && !e.name.is_empty()).map(|e| e.name.clone()).collect::<Vec<_>>();
        let (mut choices, buttons) = (of("radio button"), of("push button"));
        let confirms = |b: &String| ["ok", "finish", "apply"].contains(&norm(b).as_str());
        choices = if choices.is_empty() { buttons } else { choices.into_iter().chain(buttons.into_iter().filter(|b| !confirms(b))).collect() };
        let ioc = self.project_path(text);
        Ask { kind: "dialog".into(), subject: title.into(), question: format!("STM32CubeMX asks: {title}"), evidence: text.chars().take(700).collect(), choices, ioc, ..Default::default() }
    }

    /// Each question gets a number of its own, so that an answer never counts for a later one with the same words.
    fn ask<T>(&mut self, ask: Ask) -> R<T> {
        let still = self.s.pending.as_ref().filter(|p| Ask { n: 0, ..(*p).clone() } == ask).map(|p| p.n);
        let n = still.unwrap_or_else(|| self.s.id());
        self.s.pending = Some(Ask { n, ..ask });
        Err(Stop::Ask)
    }

    fn ask_dialog(&mut self, title: &str, text: &str, els: &[El]) -> R {
        let ask = self.ask_of(title, text, els);
        // each answer of the user is good for one more time in this plan, not for ever, and never for a download
        let same = |a: &Ask| (&a.subject, &a.evidence, &a.choices) == (&ask.subject, &ask.evidence, &ask.choices);
        if !ask.evidence.is_empty()
            && !session::must_ask_user(&format!("{title} {text}"))
            && let Some(i) = self.s.answers.iter().position(|(a, _)| same(a))
        {
            let (_, chosen) = self.s.answers.remove(i);
            return self.click_answer(&ask, &chosen);
        }
        self.ask(ask)
    }

    /// The dialog of an open question is no longer there: the user answered it in the window.
    pub fn answered_in_window(&mut self, ask: &Ask) -> R<bool> {
        if ask.kind != "dialog" || self.dialogs()?.contains(&ask.subject) {
            return Ok(false);
        }
        session::record(&ask.ioc, &format!("dialog::{}", ask.subject), &ask.subject, "answered in the CubeMX window", "user_in_window", "");
        self.s.pending = None;
        Ok(true)
    }

    /// What the user decided about an open question.
    pub fn answered(&mut self, ask: &Ask, chosen: &str, source: &str, words: &str) -> R {
        let ioc = ask.ioc.clone();
        match ask.kind.as_str() {
            "dialog" => {
                self.click_answer(ask, chosen)?;
                self.s.answers.push((ask.clone(), chosen.into()));
                session::record(&ioc, &format!("dialog::{}", ask.subject), &ask.subject, chosen, source, words);
            }
            "audit" if chosen.starts_with("proceed") => {
                for (key, what) in ask.keys.iter().zip(ask.evidence.lines()) {
                    session::record(&ioc, key, what.trim_start_matches("- "), chosen, source, words);
                }
            }
            "hangs" if chosen.starts_with("end") => {
                self.s.pending = None;
                self.w.restart()?;
                self.start_over()?;
            }
            _ => {}
        }
        self.s.pending = None;
        Ok(())
    }

    /// Click the user's answer in the dialog that is open.
    fn click_answer(&mut self, ask: &Ask, chosen: &str) -> R {
        if !self.dialogs()?.contains(&ask.subject) {
            return Ok(()); // the user was faster
        }
        let (text, els) = self.read_dialog(&ask.subject)?;
        let now = self.ask_of(&ask.subject, &text, &els);
        if (&now.evidence, &now.choices) != (&ask.evidence, &ask.choices) {
            return self.ask(now); // another question under the same title: the answer was not for this one
        }
        let hit = |role: &str, name: &str| els.iter().find(|e| e.role == role && norm(&e.name) == norm(name)).cloned();
        let mut button = hit("push button", chosen);
        if let Some(radio) = hit("radio button", chosen) {
            self.click(&radio)?;
            // "Finish" is grey until the answer allows it; after "I do not accept" there is only "Cancel"
            let mut free = |names: &[&str], seconds| self.wait(seconds, |r| Ok(r.read_dialog(&ask.subject)?.1.into_iter().find(|e| e.role == "push button" && e.is("enabled") && names.contains(&norm(&e.name).as_str()))));
            button = free(&["ok", "finish", "apply"], 2.0)?;
            if button.is_none() {
                button = free(&["cancel"], 0.5)?;
            }
        }
        let Some(button) = button else { return fail(format!("The dialog {} has no button {}.", q(&ask.subject), q(chosen))) };
        self.click(&button)?;
        self.settle(0.2)
    }

    /// File of the open project, when that is certain; for one that this plan has not saved yet, where it will be saved.
    fn project_path(&mut self, text: &str) -> String {
        let title = &self.main.title;
        let leaves = text.to_lowercase().contains("would you like to save"); // is about the old project while the new one opens
        if !leaves && (format!("{title} {text}").to_lowercase().contains("untitled") || !self.s.untitled.is_empty() && *title == self.s.untitled) {
            return if self.s.untitled.is_empty() { String::new() } else { self.target.clone() };
        }
        let open = self.open_name();
        // while CubeMX is in the middle of our own work, no other project can have been opened
        let known = (self.sure || self.s.under_way) && Path::new(&self.s.ioc).file_name().is_some_and(|n| n.eq_ignore_ascii_case(open.as_str()));
        if known { self.s.ioc.clone() } else { String::new() }
    }

    /// `demo.ioc` as the title says it; empty while the project has no file.
    fn open_name(&self) -> String {
        re!(r"STM32CubeMX (.*?\.ioc)\*?(?::|$)").captures(&self.main.title).map_or(String::new(), |m| m[1].to_string())
    }

    /// The page with the name and the folder of the project.
    fn project_page(&mut self) -> R {
        self.tab("Project Manager")?;
        self.tab("Project")?;
        Ok(())
    }

    /// File of the open project. The title has only its name, and two folders can have a file with the same name, so
    /// this is read in the Project Manager: once in each command, and again when the user was in the window.
    fn locate(&mut self) -> R<String> {
        self.refresh()?;
        let name = self.open_name();
        if self.sure || name.is_empty() || !self.dialogs()?.is_empty() {
            return Ok(self.project_path(""));
        }
        self.project_page()?;
        let field = |r: &mut Self, name: &str| -> R<Option<PathBuf>> { Ok(r.all("", |e| e.role == "text" && e.name == name && !e.value.is_empty())?.into_iter().next().map(|e| e.value.into())) };
        // ponytail: a CubeMX that has no such fields is trusted by the name in its title
        if let Some(folder) = self.wait(3.0, |r| field(r, "Toolchain Folder Location"))? {
            let place = field(self, "Project Location")?.unwrap_or_default();
            let stem = Path::new(&name).with_extension("");
            let all = [folder.join(&name), place.join(stem).join(&name), place.join(&name)].map(|p| full(&p.to_string_lossy()));
            if !all.iter().any(|p| same_file(p, &self.s.ioc)) {
                self.s.ours &= self.s.ioc.is_empty(); // the user has opened another one with this name
                self.s.ioc = all.into_iter().find(|p| Path::new(p).is_file()).unwrap_or_default();
            }
        }
        self.sure = true;
        self.tab("Pinout & Configuration")?; // a project that opens next is waited for there
        Ok(self.project_path(""))
    }

    /// Is it still the project of this plan? A new plan is meant for what is open; one that is on its way goes back to
    /// its own project. False: there is a new list of steps.
    fn same_project(&mut self) -> R<bool> {
        if self.sure || self.open_name().is_empty() {
            return Ok(true);
        }
        let (was, ours) = (self.s.ioc.clone(), self.s.ours);
        let now = self.locate()?;
        if !self.sure || was.is_empty() || same_file(&was, &now) {
            return Ok(true); // the same, or a dialog is in the way and it cannot be seen
        }
        if self.going {
            (self.s.ioc, self.s.ours) = (was, ours);
            self.start_over()?;
            return Ok(false);
        }
        self.not_ours();
        Ok(true)
    }

    /// The chip of the plan, or of the open project.
    pub fn chip_name(&self) -> String {
        self.steps.iter().find(|s| s.kind == "new").map_or_else(|| self.part(), |s| s.target.clone())
    }

    /// Is another project open than at the last look?
    fn other_project(&mut self) -> R<bool> {
        let was = self.s.title.clone();
        self.refresh()?;
        Ok(!was.is_empty() && was != self.s.title)
    }

    fn part(&self) -> String {
        self.main.title.rsplit_once(": ").and_then(|(_, p)| p.split_whitespace().next()).unwrap_or("").trim_end_matches('*').into()
    }

    fn refresh(&mut self) -> R {
        self.seen.clear();
        let snap = self.look("", false)?;
        match snap.main() {
            Some(m) => self.main = m.clone(),
            None => return fail("The STM32CubeMX window is not open."),
        }
        self.s.title = self.main.title.replace('*', "");
        Ok(())
    }

    // ---- getting around -----------------------------------------------------------------------------------

    fn tab(&mut self, name: &str) -> R<bool> {
        self.no_drive()?;
        if TOPS.contains(&name) {
            self.back_to_project()?;
        }
        let Some(tab) = self.named("page tab", name)?.into_iter().next() else { return Ok(false) };
        if !tab.is("selected") {
            self.click(&tab)?;
            self.until(0.4, |r| Ok(r.named("page tab", name)?.first().is_some_and(|t| t.is("selected")) || !r.dialogs()?.is_empty()))?;
            self.no_drive()?;
        }
        Ok(true)
    }

    fn no_drive(&mut self) -> R {
        if self.dialogs()?.iter().any(|t| t == NO_DRIVE) { self.guard(&[]) } else { Ok(()) }
    }

    /// The Home page has none of the project's tabs, and the LPBAM page has two of its own with the same names. The bar
    /// above them has a button that goes back, such as `board.ioc - Pinout & Configuration`. One click only: in the
    /// project it hides the project.
    fn back_to_project(&mut self) -> R {
        let shown = |r: &mut Self| Ok(!r.named("page tab", TOPS[2])?.is_empty());
        let way = crate::re!(r" - (Pinout & Configuration|Clock Configuration|Project Manager|Tools|RIF)$");
        if shown(self)? {
            self.stuck = 0.0;
            return Ok(());
        }
        if self.w.now() < self.stuck || self.until(0.3, shown)? {
            return Ok(());
        }
        // both from one look: the project may come up between two
        let bar = self.all("", |e| e.role == "page tab" && e.name == TOPS[2] || e.role == "push button" && e.is("enabled") && way.is_match(&e.name))?;
        let [back] = &bar[..] else { return Ok(()) };
        if back.role == "push button" {
            self.click(back)?;
            self.stuck = if self.until(5.0, shown)? { 0.0 } else { self.w.now() + 10.0 };
        }
        Ok(())
    }

    fn page(&mut self) -> R<String> {
        Ok(self.els(&["label"])?.iter().find_map(|e| e.name.strip_suffix(" Mode and Configuration").map(String::from)).unwrap_or_default())
    }

    fn search_box(&mut self) -> R<Option<El>> {
        Ok(self.named("combo box", "FindPeripheralComboBox")?.into_iter().next())
    }

    /// The peripherals of this chip. While a search is in the box only the hits are listed; the helper stops at 120.
    fn pages(&mut self) -> R<Vec<String>> {
        Ok(self.search_box()?.filter(|b| b.value.is_empty() && b.items.len() < 120).map(|b| b.items).unwrap_or_default())
    }

    pub fn open_page(&mut self, ip: &str) -> R {
        if self.try_page(ip)? {
            return Ok(());
        }
        let shown = self.page()?;
        // one page alone can be closed for a reason, such as that of the timer that is the time base
        if self.try_page(if norm(ip) == "rcc" { "GPIO" } else { "RCC" })? {
            return fail(format!("CubeMX has no page for {} now; another setting may have taken it.", q(ip)));
        }
        fail(format!("{NO_PAGE} {}: it shows {}.", q(ip), q(&shown)))
    }

    fn try_page(&mut self, ip: &str) -> R<bool> {
        self.tab("Pinout & Configuration")?;
        let want = norm(ip);
        if norm(&self.page()?) == want {
            return Ok(true);
        }
        let Some(search) = self.wait(3.0, |r| r.search_box())? else {
            let front = self.dialogs()?.pop().or(self.els(&["page tab"])?.into_iter().find(|t| t.is("selected")).map(|t| t.name));
            return fail(format!("The peripheral list is not on screen{}.", front.map_or(String::new(), |f| format!(": CubeMX shows {}", q(&f)))));
        };
        // just after a new project the list is still that of the last chip
        if !self.until(2.0, |r| r.pages().map(|p| p.is_empty() || p.iter().any(|x| norm(x) == want)))? {
            let pages: Vec<String> = self.pages()?.into_iter().filter(|p| !p.contains('.')).collect();
            return fail(format!("No page called {} on this chip. Pages: {}", q(ip), list(&pages)));
        }
        for by_click in [["nvics", "nvicns"].contains(&want.as_str()), true, false, true] {
            let r = search.rect; // in a narrow left pane its middle is cut off, and a click there misses it
            self.click_at(r.x + (r.width / 2).min(40), r.cy(), 3)?;
            self.overwrite(ip)?; // three clicks do not always select what is left from the last search
            if !self.until(0.5, |r| Ok(r.search_box()?.is_some_and(|b| norm(&b.value) == want)))? {
                self.keys("esc")?;
                continue;
            }
            if by_click {
                // Enter does nothing for NVIC_S and NVIC_NS, and now and then for others
                let offer = self.wait(1.0, |r| Ok(r.els(&["list item"])?.into_iter().find(|e| e.name.eq_ignore_ascii_case(ip))))?;
                if let Some(offer) = offer {
                    self.click(&offer)?;
                }
            } else {
                self.keys("enter")?;
            }
            if self.until(1.5, |r| Ok(norm(&r.page()?) == want))? {
                self.share_room()?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn heads(&mut self) -> R<Option<(Rect, Rect)>> {
        let mut found: Vec<El> = self.els(&["label"])?.into_iter().filter(|e| (e.name == "Mode" || e.name == "Configuration") && e.rect.width > 150).collect();
        found.sort_by_key(|e| e.rect.width); // the widest one is the heading
        let of = |name: &str| found.iter().rfind(|e| e.name == name).map(|e| e.rect);
        Ok(of("Configuration").map(|c| (of("Mode").unwrap_or(c), c))) // some GPIO pages have no Mode part
    }

    /// The headings Mode and Configuration of the middle pane.
    fn panes(&mut self) -> R<(Rect, Rect)> {
        let Some((mode, conf)) = self.wait(1.5, |r| r.heads())? else { return fail("The Mode/Configuration pane is not on screen.") };
        // Some projects open with this pane so narrow that text boxes and table columns are cut off.
        let want = 640.min(self.main.rect.right() - conf.x - 250); // 250: the chip picture still needs room
        if conf.width < want - 40 && !self.widened {
            self.widened = true;
            self.chip_box = None;
            let y = if mode != conf { conf.y - 40 } else { conf.y + 100 };
            self.act(Act::Drag { x: conf.right() + 4, y, x2: conf.x + want, y2: y })?;
            self.settle(0.3)?;
            return Ok(self.wait(1.5, |r| r.heads())?.unwrap_or((mode, conf)));
        }
        Ok((mode, conf))
    }

    /// The divider between Mode and Configuration is the same for all pages. On a small screen the pin form has no
    /// room under the pin table, so the Mode part of GPIO, which is empty, gives its own; other pages get it back, as far
    /// as there is room: under 340 the help box of a parameter covers the whole table.
    fn share_room(&mut self) -> R {
        let (mode, conf) = self.panes()?;
        let gpio = norm(&self.page()?) == "gpio";
        let has = conf.y - mode.bottom();
        let foot = self.main.rect.bottom();
        let give = if gpio && has > 120 && foot - conf.y < 640 {
            20
        } else if !gpio && mode != conf && (has < 100 || has > 120 && foot - conf.y < 340) {
            (self.main.rect.height * 3 / 10).min(foot - mode.bottom() - 400).max(110)
        } else {
            return Ok(());
        };
        self.act(Act::Drag { x: conf.x + 60, y: conf.y - 4, x2: conf.x + 60, y2: mode.bottom() + give })?;
        self.settle(0.3)
    }

    // ---- one step and its tries -----------------------------------------------------------------------------

    /// One step with its receipt. `redo` is the plan line that does just this, for a later try.
    fn todo(&mut self, name: &str, redo: Option<&Step>, f: &mut dyn FnMut(&mut Self) -> R<Status>) -> R {
        self.s.run.steps += 1;
        self.sign(name, 15);
        let n = self.receipts.len();
        let (mut rec, mut entry, mut tries) = (Receipt { step: name.into(), ..Default::default() }, 0, 0);
        let most = if self.round == Round::First { TRIES } else { 2 };
        let end = loop {
            match f(self) {
                Ok(status) => {
                    rec.status = status;
                    if tries > 0 {
                        rec.message.clear();
                        rec.step += if tries == 1 { " (second try)" } else { " (third try)" };
                        self.solved(entry, "tried again at once");
                    }
                    break Ok(());
                }
                Err(Stop::Interrupted) => self.receipts.truncate(n),
                Err(Stop::Fail(why)) => {
                    tries += 1;
                    if tries == 1 {
                        entry = self.note_failure(name, &why);
                    }
                    // a page that was left and opened again and still has nothing with this name will not get it by waiting
                    let absent = why.contains(ABSENT);
                    let defer = self.defer_mode && why.starts_with("CubeMX refused ");
                    let last = tries >= most || defer || hopeless(&why) || why.starts_with(REFUSED) || absent && (why == rec.message || self.round != Round::First);
                    (rec.status, rec.message) = (BAD, why);
                    if last {
                        break Ok(());
                    }
                    self.receipts.truncate(n);
                    match self.calm(if absent { 2 } else { tries }, redo.is_some()) {
                        Err(stop @ (Stop::Gone(_) | Stop::Busy | Stop::Ask)) => break Err(stop),
                        Err(Stop::Fail(why)) if why.starts_with(NO_PAGE) => {
                            rec.message = why; // the page was empty: CubeMX has lost track, and more tries only take time
                            break Ok(());
                        }
                        _ => {}
                    }
                }
                Err(stop) => break Err(stop),
            }
        };
        match end {
            Err(Stop::Ask) => rec.status = "needs_user_decision",
            Err(Stop::Busy | Stop::Later) => rec.status = "waiting",
            Err(stop) => return Err(stop),
            Ok(()) => {
                if let Some(redo) = redo {
                    self.remember(&rec, redo, entry);
                }
            }
        }
        self.receipts.push(rec.clone());
        end?;
        if rec.status == BAD && (name.starts_with("new ") || name.starts_with("open ")) {
            return fail(rec.message); // everything after this would land in the wrong project
        }
        Ok(())
    }

    /// Between two tries: let CubeMX finish, close what is open, and before the third one leave the page.
    fn calm(&mut self, tries: u32, on_page: bool) -> R {
        self.settle(if tries == 1 { 0.3 } else { 1.0 })?;
        if !self.els(&["list item"])?.is_empty() {
            self.keys("esc")?; // a list left open would take the next click
            self.settle(0.05)?;
        }
        if tries >= 2 && on_page && self.dialogs()?.is_empty() {
            let page = self.page()?;
            if !page.is_empty() {
                self.open_page(if norm(&page) == "gpio" { "RCC" } else { "GPIO" })?;
                self.open_page(&page)?;
            }
        }
        Ok(())
    }

    /// For the log: what failed at first. Labels and paths are the user's and stay out of it.
    fn note_failure(&mut self, name: &str, why: &str) -> u64 {
        let id = self.s.id();
        if !name.starts_with("save ") && !name.starts_with("open ") && self.round == Round::First {
            let has_label = name.to_lowercase().contains("label=");
            let step = re!(r"(?i)(label=).*").replace(name, "$1...").chars().take(120).collect();
            let why = if has_label { String::new() } else { why.chars().take(200).collect() };
            self.s.run.failed.push(Entry { id, step, why, solved: String::new() });
        }
        id
    }

    fn solved(&mut self, id: u64, how: &str) {
        if let Some(e) = self.s.run.failed.iter_mut().find(|e| e.id == id) {
            e.solved = how.into();
        }
    }

    fn remember(&mut self, rec: &Receipt, redo: &Step, log: u64) {
        if rec.status == BAD {
            self.s.failed.push(Failed { step: rec.step.clone(), why: rec.message.clone(), redo: redo.clone(), tried: self.round != Round::First, old: false, log });
            return;
        }
        let Some((key, val)) = redo.opts.first().filter(|_| redo.kind == "set").cloned() else { return };
        if self.round == Round::OneSetting {
            // failed in its place and works now: it was too early. When CubeMX refused it, that was about the values of this project
            if !self.s.failed.iter().any(|f| !f.old && !f.tried && f.why.starts_with(REFUSED) && (&f.redo.target, &f.redo.opts) == (&redo.target, &redo.opts)) {
                self.s.learned.push(learn::late(&redo.target, &key));
            }
            return;
        }
        // the AI's own correction, a call later
        let old: Vec<Failed> = self.s.failed.iter().filter(|f| f.old).cloned().collect();
        for f in old {
            let (rule, how) = match learn::reworded(&f.redo, &f.why, &redo.target, &key, &val) {
                Taught::Nothing => continue,
                Taught::SameLine => (None, "the AI sent it again"),
                Taught::Rule(r) => (Some(r), "the AI sent it differently"),
            };
            self.s.failed.retain(|x| *x != f);
            self.s.learned.extend(rule);
            self.solved(f.log, how);
        }
    }

    fn op(&mut self, step: &Step) -> R {
        loop {
            let n = self.receipts.len();
            let end = match step.kind.as_str() {
                "new" => self.op_new(step),
                "open" => self.op_open(step),
                "reopen" => self.op_reopen(step),
                "pin" => self.op_pin(step),
                "set" => self.op_set(step),
                "task" => self.op_rtos(0, "Task Name", step),
                "queue" => self.op_rtos(1, "Queue Name", step),
                "dma" => self.op_dma(step),
                "irq" => self.op_irq(step),
                "clock" => self.op_clock(step),
                "toolchain" => self.todo(&format!("toolchain {}", step.target), Some(step), &mut |r| r.set_toolchain(&step.target)),
                "save" => self.op_save(step),
                // the AI has to send these lines again anyway, and after a failed save it could be another project
                "generate" | "build" if self.still_bad().iter().any(|r| r.step != "generate") => {
                    self.receipts.push(Receipt { step: step.kind.clone(), status: "skipped", message: String::new() });
                    Ok(())
                }
                "generate" => self.todo("generate", None, &mut |r| {
                    r.s.stale = true;
                    let done = r.generate(true)?;
                    r.s.stale = false;
                    Ok(done)
                }),
                "build" => self.op_build(),
                "lesson" => self.op_lesson(step),
                other => fail(format!("There is no step {}.", q(other))),
            };
            if !matches!(end, Err(Stop::Interrupted)) {
                return end;
            }
            self.receipts.truncate(n);
        }
    }

    // ---- peripheral settings --------------------------------------------------------------------------------

    fn op_set(&mut self, step: &Step) -> R {
        let mut step = step.clone();
        if norm(&step.target) == "sys" && step.opt("debug").is_some() && self.trustzone_on()? {
            step.target = "DEBUG".into(); // SYS is split in SYS_S and SYS_NS there, and Debug has a page of its own
        }
        let target = step.target.clone();
        if step.opts.is_empty() {
            self.todo(&format!("open {target}"), None, &mut |r| r.open_page(&target).map(|_| DONE))?;
        }
        self.s.pages.push(target.clone());
        // all is greyed out before the context, and a mode brings its values: with one channel on, a name fits that
        // channel only, and with all of them on it is clear that the line does not say which
        let st = self.names_of(&target)?;
        let is_value = |k: &str| bare(k) == k && st.as_ref().is_some_and(|n| !n.has_field(k) && n.has_param(k.rsplit('>').next().unwrap_or(k)));
        let mut opts: Vec<(u64, &(String, String))> = (step.id..).zip(&step.opts).collect();
        opts.sort_by_key(|(_, (k, _))| (norm(k) != "context", is_value(k)));
        let mut modes = self.round == Round::First;
        for (idx, (n, (key, val))) in opts.iter().enumerate() {
            if modes && is_value(key) {
                modes = false;
                self.modes_again(&target)?;
            }
            if self.had_it(&target, *n, key)? {
                continue;
            }
            // which group the lines after an unclear one mean is not clear either
            let no_group = match st.as_ref().map_or(0, |n| n.groups(bare(key))) {
                0 => !bare(key).contains('>'),
                groups => groups > 1,
            };
            let unclear = |r: &Receipt| r.status == BAD && r.message.contains(UNCLEAR) && r.step.split_once(": ").is_some_and(|(page, _)| norm(page) == norm(&target));
            let why = match self.s.judged.get(n) {
                Some(why) if !why.is_empty() || self.round == Round::First => why.clone(),
                _ if no_group && self.receipts.iter().any(unclear) => format!("Not tried: another line for {target} {UNCLEAR}, so it is not clear where this one belongs."),
                _ => String::new(),
            };
            if !why.is_empty() {
                self.s.judged.insert(*n, why.clone());
                if *n >= self.s.first {
                    self.receipts.push(Receipt { step: format!("{target}: {key}={val}"), status: BAD, message: why });
                }
                continue; // that of an earlier plan was in the answer to that plan
            }
            let rule = step.learned.iter().find(|l| l.key == *key && l.val == *val).cloned();
            let more_modes = modes && !is_value(key) && opts[idx + 1..].iter().any(|(_, (k, _))| !is_value(k));
            self.defer_mode = more_modes;
            let res = self.one_line(*n, &target, key, val, if rule.is_some() { " (learned)" } else { "" });
            self.defer_mode = false;
            res?;
            if let Some(l) = rule
                && self.receipts.last().is_some_and(|r| r.status == BAD)
            {
                learn::drop_rule(&l.rule);
                if (&l.was_key, &l.was_val) != (key, val) {
                    self.receipts.pop();
                    self.s.failed.pop();
                    self.one_line(*n, &target, &l.was_key, &l.was_val, "")?;
                }
            }
            // one that failed in another way can get another answer when it is done again
            match self.receipts.last() {
                Some(r) if r.status != BAD => _ = self.s.judged.insert(*n, String::new()),
                Some(r) if r.message.contains(UNCLEAR) => _ = self.s.judged.insert(*n, r.message.clone()),
                _ => _ = self.s.judged.remove(n),
            }
        }
        if modes && step.opts.len() > 1 {
            self.modes_again(&target)?;
        }
        Ok(())
    }

    /// A line that worked and has no group in the plan although it could mean several: all of them had the value, such as
    /// `Wait=Disable` before any bank is on. It did nothing, and what a later line switches on is not against it.
    fn had_it(&mut self, page: &str, n: u64, key: &str) -> R<bool> {
        Ok(self.s.judged.get(&n).is_some_and(|why| why.is_empty()) && self.names_of(page)?.is_some_and(|names| names.groups(bare(key)) > 1))
    }

    /// The modes of this peripheral that failed, once more now that the others are set.
    fn modes_again(&mut self, target: &str) -> R {
        let (mine, rest): (Vec<Failed>, Vec<Failed>) = std::mem::take(&mut self.s.failed).into_iter().partition(|f| !f.old && !f.tried && norm(&f.redo.target) == norm(target));
        self.s.failed = mine;
        let done = if self.s.failed.is_empty() { Ok(true) } else { self.once_more(self.end) };
        self.s.failed.iter_mut().for_each(|f| f.tried = false); // the end of the plan is one more chance
        self.s.failed.splice(..0, rest);
        done.map(|_| ())
    }

    fn one_line(&mut self, n: u64, target: &str, key: &str, val: &str, note: &str) -> R {
        let redo = Step { id: n, kind: "set".into(), line: format!("{target}: {key}={val}"), target: target.into(), opts: vec![(key.into(), val.into())], rank: 3.0, learned: vec![] };
        self.named = None;
        let done = self.todo(&format!("{}{note}", redo.line), Some(&redo), &mut |r| {
            r.open_page(target)?;
            r.at = n;
            let named = r.named.as_ref().map(|(name, _)| name.clone()); // it keeps to the group that it took
            r.one_setting(named.as_deref().unwrap_or(key), val)
        });
        let Some((name, why)) = self.named.take() else { return done };
        self.name_group(n, &name);
        if !why.is_empty() && self.receipts.last().is_some_and(|r| r.status != BAD) {
            let step = format!("{target}: the name is there more than once, so the {why}: {}. For another one write 'Group > Name=...'", q(name.rsplit_once(" > ").map_or("", |(group, _)| group)));
            if !self.receipts.iter().any(|r| r.step == step) {
                self.receipts.push(Receipt { step, status: "ok", message: String::new() });
            }
        }
        done
    }

    /// A line without its group has found one. From now on the plan names it, so that the retry, the second pass, the start
    /// after a crash and the check of the saved file all mean the same one.
    fn name_group(&mut self, n: u64, name: &str) {
        let s = &mut self.s;
        let plans = s.all.iter_mut().chain(&mut s.seen).chain(s.rest.iter_mut().flat_map(|(steps, _)| steps)).chain(&mut self.steps);
        for step in plans.chain(s.failed.iter_mut().map(|f| &mut f.redo)).filter(|s| s.kind == "set" && s.id <= n) {
            if let Some((key, _)) = step.opts.get_mut((n - step.id) as usize) {
                *key = name.into();
            }
        }
    }

    /// Does another line of this plan name this control and put something there? Later ones count too, so that a retry or a
    /// second pass has the same answer.
    fn claimed(&self, page: &str, e: &El) -> bool {
        let mine = self.s.all.iter().filter(|s| s.kind == "set" && s.id >= self.s.first && norm(&s.target) == norm(page)).flat_map(|s| (s.id..).zip(&s.opts));
        let others = mine.filter(|(n, _)| *n != self.at);
        // a box can have the name of the value: 'I2S/PCM Protocol=Basic' is the box 'Basic'
        let here = |(k, v): &(String, String)| bare(k).rsplit_once('>').is_some_and(|(above, name)| (norm(name) == norm(label(e)) || !has_list(e) && norm(v) == norm(label(e))) && below(e, above));
        others.filter(|(_, o)| here(o)).last().is_some_and(|(_, (_, v))| !is_off(v))
    }

    fn one_setting(&mut self, key: &str, val: &str) -> R<Status> {
        let page = norm(&self.page()?);
        // the Mode pane, when a parameter has the same name
        let key = bare(key);
        if norm(key) == "context" {
            return self.set_context(val);
        }
        // 'SDRAM 1' is a group of the Mode pane and a tab
        let in_mode = self.names()?.is_some_and(|n| n.groups(key) > 0);
        if let Some((tab, rest)) = key.split_once('>').filter(|_| !in_mode)
            && self.tab(tab.trim())?
        {
            return self.set_param(rest.trim(), val);
        }
        // folded away it must not lose against parameters with a longer name, such as 'Audio Mode' for 'Mode'
        let sure = self.names()?.is_some_and(|n| n.has_field(key) && !n.has_param(key.rsplit('>').next().unwrap_or(key)));
        let mut found = self.mode_control(key, val, sure)?;
        if found.is_none() && norm(key) == "debug" && page == "sys" {
            self.open_page("DEBUG")?; // H7 and U5 have it on a page of its own
            found = self.wait(1.0, |r| r.mode_control(key, val, false))?;
        }
        if let Some(e) = found {
            return self.set_found(e, key, val);
        }
        let seen = self.find_param_tab(key);
        if let Ok(true) = seen {
            return self.set_param(key, val);
        }
        // some settings are invisible until another one is on
        let switch = match page.as_str() {
            "pwr" if norm(key) == "powerregulator" => Some(("Power saving mode", "on")),
            p if p.starts_with("adc") && !norm(key).contains("inject") && norm(key) != "enableregularconversions" => Some(("Enable Regular Conversions", "Enable")), // U5, WBA, WL
            _ => None,
        };
        if let (Ok(_) | Err(Stop::Fail(_)), Some((switch, on))) = (&seen, switch) {
            match self.one_setting(switch, on) {
                Ok(DONE) => {
                    self.receipts.push(Receipt { step: format!("{}: {switch}={on} (needed for {key})", page.to_uppercase()), status: DONE, message: String::new() });
                    self.until(1.0, |r| r.find_param_tab(key).or_else(|e| if let Stop::Fail(_) = e { Ok(false) } else { Err(e) }))?;
                    return self.one_setting(key, val);
                }
                Ok(_) | Err(Stop::Fail(_)) => {}
                Err(stop) => return Err(stop),
            }
        }
        seen?;
        if let Some(e) = self.mode_control(key, val, true)? {
            return self.set_found(e, key, val);
        }
        let (page, modes, params) = (self.page()?, self.mode_names()?, self.param_names()?);
        let known = self.names()?.is_some_and(|n| n.has_field(key) || n.has_param(key.rsplit('>').next().unwrap_or(key)));
        let hint = if known { " ST has a setting with this name, so another one must be set first." } else { "" };
        fail(format!("{page} has no setting {} now.{hint} Mode pane: {}. This tab: {}", q(key), list(&modes), list(&params)))
    }

    /// ST's names for the page that is open.
    fn names(&mut self) -> R<Option<Rc<Names>>> {
        let page = self.page()?;
        self.names_of(&page)
    }

    fn names_of(&mut self, page: &str) -> R<Option<Rc<Names>>> {
        if let Err(stop @ (Stop::Gone(_) | Stop::Interrupted)) = self.chip() {
            return Err(stop); // without ST's files it goes on by what the screen shows
        }
        let file = self.chip.iter().flat_map(|c| &c.ips).find(|(ip, _)| ip.eq_ignore_ascii_case(page)).map(|(_, file)| file.clone());
        Ok(file.and_then(|f| self.w.names(&f)))
    }

    /// The 'Runtime contexts' choice of this page (TrustZone or two-core projects only).
    fn contexts(&mut self) -> R<Vec<El>> {
        self.all("", |e| e.role == "radio button" && e.row_label.starts_with("Runtime context"))
    }

    fn set_context(&mut self, val: &str) -> R<Status> {
        let page = self.page()?;
        let Some(offers) = self.wait(1.0, |r| Ok(Some(r.contexts()?).filter(|c| !c.is_empty())))? else {
            return fail(format!("{page} has no context to choose here; leave 'context' out."));
        };
        let at = offers[context_of(&offers.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), val)?].clone();
        if at.checked_state == "true" {
            return Ok(SAME);
        }
        if !at.is("enabled") {
            return fail(format!("{page} cannot run in {}.", at.name));
        }
        self.click(&at)?;
        self.guard(&[])?;
        if !self.until(1.5, |r| Ok(r.contexts()?.iter().any(|e| e.name == at.name && e.checked_state == "true")))? {
            return fail(format!("{page} did not switch to {}.", at.name));
        }
        Ok(DONE)
    }

    fn greyed<T>(&mut self, key: &str) -> R<T> {
        let c = self.contexts()?;
        if !c.is_empty() && !c.iter().any(|e| e.checked_state == "true") {
            let names: Vec<&str> = c.iter().map(|e| e.name.as_str()).collect();
            let page = self.page()?;
            return fail(format!("{} is greyed out until {page} has a context: add context=... (one of {}).", q(key), list(&names)));
        }
        fail(format!("{} is greyed out: another setting or pin blocks it.", q(key)))
    }

    /// Look for the setting on the open tab, then on the other parameter tabs of the page.
    fn find_param_tab(&mut self, key: &str) -> R<bool> {
        let conf = self.panes()?.1;
        // 'All Channels' of a GPDMA has captions that can be typed over and never reach the code
        let other = ["nvicsettings", "dmasettings", "gpiosettings", "userconstants", "allchannels"];
        let mut tabs = self.all("", |t| t.role == "page tab" && t.rect.y > conf.bottom())?;
        let captions = tabs.iter().any(|t| t.is("selected") && norm(&t.name) == "allchannels");
        tabs.retain(|t| !other.contains(&norm(&t.name).as_str()));
        tabs.sort_by_key(|t| (!t.is("selected"), norm(&t.name) != "parametersettings"));
        let channels: Vec<&str> = tabs.iter().map(|t| t.name.as_str()).filter(|t| is_channel(t)).collect();
        if !captions && tabs.first().is_none_or(|t| !t.is("selected")) && self.param(key)?.is_some() {
            return Ok(true);
        }
        for t in &tabs {
            if !t.is("selected") {
                self.click(t)?;
                self.until(0.3, |r| Ok(r.named("page tab", &t.name)?.first().is_some_and(|x| x.is("selected"))))?;
            }
            if self.param(key)?.is_some() {
                if channels.len() > 1 && is_channel(&t.name) {
                    return fail(format!("This page has a tab for each channel: {}. Write '{} > {key}=...'.", list(&channels), t.name));
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What stands in the Mode pane.
    fn in_mode(&mut self) -> R<Vec<El>> {
        let (mode, conf) = self.panes()?;
        let roles = ["combo box", "spin box", "check box", "radio button", "tree item"];
        self.all("", |e| roles.contains(&e.role.as_str()) && !e.is("hidden") && mode.bottom() <= e.rect.cy() && e.rect.cy() < conf.y && mode.x <= e.rect.cx() && e.rect.cx() <= mode.right())
    }

    /// All rows of the Mode pane, also those of folded groups and those out of view.
    fn mode_rows(&mut self) -> R<Vec<El>> {
        let (mode, conf) = self.panes()?;
        self.act(Act::Unfold { x: mode.x + 60, y: (mode.bottom() + conf.y) / 2 })?;
        Ok(self.look("", true)?.rows.iter().filter(|e| mode.x <= e.rect.cx() && e.rect.cx() <= mode.right()).cloned().collect())
    }

    fn mode_names(&mut self) -> R<Vec<String>> {
        let mut rows = self.mode_rows()?;
        if rows.is_empty() {
            rows = self.in_mode()?; // no tree, or one without a row
        }
        let mut names: Vec<String> = rows.iter().map(|e| first(&[&e.row_label, &e.name]).to_string()).collect();
        names.dedup();
        names.truncate(60);
        Ok(names)
    }

    /// The control of the Mode pane with this name, and `everywhere` also when it is folded away or out of view: then it
    /// is brought into view.
    fn mode_control(&mut self, key: &str, val: &str, everywhere: bool) -> R<Option<El>> {
        let names = self.names()?;
        let mut seen = self.in_mode()?;
        let near = control(&seen, key, val, names.as_deref());
        // one without a group has no twin in another group
        let single = |i: usize| names.as_ref().map_or(seen[i].col_header.is_empty(), |n| n.is_one(key));
        match near {
            // else another one with this name may be folded away or out of view
            Ok(Some((i, Fit::Sure))) if single(i) => {
                self.fit = Fit::Sure;
                return Ok(Some(seen.swap_remove(i)));
            }
            Ok(None) if !everywhere => return Ok(None),
            _ => {}
        }
        let rows = self.mode_rows()?;
        // a list with one choice left is a tick box with the name of the choice
        let found = match control(&rows, key, val, names.as_deref())? {
            None if names.is_some_and(|n| n.is_choice(key, val)) => {
                let above = key.rsplit_once('>').map_or("", |(above, _)| above);
                one_of(&rows, key, val, (0..rows.len()).filter(|i| rows[*i].role == "check box" && norm(&rows[*i].name) == norm(val) && below(&rows[*i], above)).collect())?
            }
            found => found,
        };
        let Some((i, fit)) = found else {
            let Some((i, fit)) = near? else { return Ok(None) }; // no tree, or one without a row
            self.fit = fit;
            return Ok(Some(seen.swap_remove(i)));
        };
        self.fit = fit;
        self.act(Act::ShowRow(rows[i].rect))?;
        let now = self.look("", true)?.rows.iter().find(|e| (&e.role, &e.name, &e.row_label, e.row) == (&rows[i].role, &rows[i].name, &rows[i].row_label, rows[i].row)).cloned();
        Ok(now)
    }

    /// Set what `mode_control` found for a line of the plan, and say which one that was when it has a twin.
    fn set_found(&mut self, e: El, key: &str, val: &str) -> R<Status> {
        // CubeMX does not even show some settings of a bank that is off, so the one on the screen can have a twin as well
        let twin = self.names()?.is_some_and(|n| n.groups(bare(key)) > 1);
        if (twin || self.fit == Fit::No) && !e.is("enabled") && !is_off(val) {
            return self.greyed(&in_group(&e.col_header, key)); // an old value there is no answer
        }
        let why = match self.fit {
            // the banks that later lines switch on can be on already, or not yet
            Fit::Only if self.s.reopened => "only one in use was taken",
            Fit::Only | Fit::All => "",
            Fit::Sure if twin => "",
            Fit::There => "one in use was taken",
            Fit::Guess => "first free place was used",
            Fit::Sure | Fit::No => return self.set_mode(e, key, val),
        };
        if !e.col_header.is_empty() {
            if !has_list(&e) && !self.names()?.is_some_and(|n| n.is_choice(key, val)) {
                tick(key, val)?;
            }
            let short = norm(label(&e)).starts_with(&norm(key.rsplit('>').next().unwrap_or(key)));
            let (page, name) = (self.page()?, in_group(&e.col_header, if short { label(&e) } else { key }));
            // a value that another line has put there: this one means another group, or it would not be in the plan
            if self.fit != Fit::All && self.claimed(&page, &e) {
                return fail(format!("{} {UNCLEAR}, and this plan names {} already. For another one write 'Group > Name=...'.", q(key), q(&name)));
            }
            self.named = Some((name, why));
        }
        self.set_mode(e, key, val)
    }

    fn set_mode(&mut self, e: El, key: &str, val: &str) -> R<Status> {
        let done = self.change_mode(e, key, val)?;
        if done == DONE {
            let page = self.page()?.to_uppercase();
            self.s.modes_set.insert(page);
        }
        Ok(done)
    }

    fn change_mode(&mut self, e: El, key: &str, val: &str) -> R<Status> {
        let key = &in_group(&e.col_header, key); // so that it is looked at again, and not another one with its name
        if has_list(&e) {
            if same_value(&e.value, val) {
                return Ok(SAME);
            }
            if !e.is("enabled") {
                return self.greyed(key);
            }
            let choice = if e.items.is_empty() { val.to_string() } else { e.items[best(&e.items, val)?].clone() };
            if same_value(&e.value, &choice) {
                return Ok(SAME);
            }
            if e.role == "combo box" {
                self.pick(&e, &choice, false)?;
            } else {
                self.click_at(e.rect.x + 20, e.rect.cy(), 1)?;
                if !self.until(1.0, |r| Ok(r.w.focused().is_some_and(|f| f.role == "text" && (f.rect.cy() - e.rect.cy()).abs() < 14)))? {
                    return fail(format!("The field {} did not take the cursor.", q(key)));
                }
                self.overwrite(&choice)?;
                self.keys("enter")?;
            }
            self.guard_value()?;
            let patience = if self.defer_mode { 0.5 } else { 1.5 };
            if !self.until(patience, |r| {
                let ok = r.mode_control(key, &choice, true)?.is_some_and(|x| same_value(&x.value, &choice));
                if !r.dialogs()?.is_empty() {
                    r.guard_value()?;
                    r.seen.clear();
                    return Ok(r.mode_control(key, &choice, true)?.is_some_and(|x| same_value(&x.value, &choice)));
                }
                Ok(ok)
            })? {
                let shown = self.mode_control(key, &choice, true)?.map_or(String::new(), |x| x.value);
                return fail(format!("CubeMX refused {} (it shows {}); a pin or another mode is in the way.", q(&choice), q(&shown)));
            }
            return Ok(DONE);
        }
        // a box can stand for the only choice of a list, such as 'Activated'
        let named = tick(key, val).is_err() && self.names()?.is_some_and(|n| n.is_choice(key, val));
        let want = if named { "true" } else { tick(key, val)? };
        if e.checked_state == want {
            return Ok(SAME);
        }
        if !e.is("enabled") {
            return self.greyed(key);
        }
        self.click_at(e.rect.x + 10, e.rect.cy(), 1)?;
        self.guard_value()?;
        if !self.until(1.5, |r| {
            let ok = r.mode_control(key, val, true)?.is_some_and(|x| x.checked_state == want);
            if !r.dialogs()?.is_empty() {
                r.guard_value()?;
                r.seen.clear();
                return Ok(r.mode_control(key, val, true)?.is_some_and(|x| x.checked_state == want));
            }
            Ok(ok)
        })? {
            return fail(format!("{} did not change; it is probably greyed out.", q(key)));
        }
        Ok(DONE)
    }

    /// Every row of the tables in the Configuration pane, also those scrolled out of view.
    fn table_rows(&mut self, header: &str) -> R<Vec<Vec<Cell>>> {
        let conf = self.panes()?.1;
        let snap = self.look("", true)?;
        let mine = snap.tables.iter().filter(|t| {
            let r = t.table_rect;
            r.x >= conf.x - 5 && r.right() <= conf.right() + 40 && r.right() > conf.x + 100 && (header.is_empty() || t.headers.iter().any(|h| h == header))
        });
        Ok(mine.flat_map(|t| t.rows.iter().filter(|r| !r.is_empty()).cloned()).collect())
    }

    /// Scroll the Configuration pane until the element is inside the window.
    /// `at` is the cell of a table that it is, when that is known: then it is shown at once.
    fn reveal(&mut self, over: &str, at: Option<&Cell>, want: &mut dyn FnMut(&mut Self, &El) -> R<bool>) -> R<Option<El>> {
        let conf = self.panes()?.1;
        let form = over == "combo box"; // the pin form scrolls in a small box of its own under the table
        let foot = self.main.rect.bottom();
        let mut at = at.map(|c| Act::ShowCell { table: c.table, row: c.row, col: c.col });
        let mut asked = !form;
        for way in [3, -3, 3] {
            let mut before: Vec<(String, i32)> = vec![];
            for _ in 0..40 {
                let all = self.look("", false)?.elements.clone();
                let in_pane = |e: &El| conf.x <= e.rect.x + 5 && e.rect.x < conf.right() && e.rect.y > conf.bottom();
                // the help box of the selected row lies over the last rows; what is above the form is hidden by the table
                let low = all.iter().filter(|e| e.role == "text" && e.value.starts_with("<html") && in_pane(e) && e.rect.y > conf.bottom() + 100).map(|e| e.rect.y).min().unwrap_or(foot).min(foot);
                let high = if form { all.iter().filter(|e| e.role == "table" && in_pane(e)).map(|e| e.rect.bottom()).max().unwrap_or(conf.bottom()) } else { conf.bottom() };
                for e in all.iter().filter(|e| !e.is("hidden") && high <= e.rect.y + if form { 4 } else { 0 } && e.rect.cy() <= low - 4) {
                    if want(self, e)? {
                        return Ok(Some(e.clone()));
                    }
                }
                if !std::mem::replace(&mut asked, true) {
                    // the wheel does not move the form of a DMA request; what is scrolled away has its place outside the pane
                    for e in all.iter().filter(|e| in_pane(e) || e.is("hidden")) {
                        if want(self, e)? {
                            at = Some(Act::Show(e.rect));
                            break;
                        }
                    }
                }
                if let Some(show) = at.take() {
                    self.show(show)?;
                    continue;
                }
                let inside: Vec<&El> = all.iter().filter(|e| !e.is("hidden") && e.rect.y > high && conf.x <= e.rect.x && e.rect.x < conf.right() && e.rect.bottom() <= low).collect();
                let now: Vec<(String, i32)> = inside.iter().map(|e| (e.name.clone(), e.rect.y)).collect();
                if now == before && !now.is_empty() {
                    break;
                }
                // over a row, not over the foot of the pane: a help box covers it once a row is selected
                let rows: Vec<&&El> = inside.iter().filter(|e| e.role == over).collect();
                let at = if rows.is_empty() { inside.get(inside.len() / 2).copied() } else { rows.get(rows.len() / 2).map(|e| **e) };
                let (x, y) = at.map_or((conf.x + 40, (high + low) / 2), |e| (e.rect.x + 20, e.rect.cy()));
                before = now;
                self.scroll(x, y, way)?;
            }
        }
        Ok(None)
    }

    fn set_param(&mut self, key: &str, val: &str) -> R<Status> {
        let Some((mut label, mut value)) = self.wait(0.6, |r| r.param(key))? else {
            let names = self.param_names()?;
            return fail(format!("No setting called {}. On this page: {}", q(key), list(&names)));
        };
        let is_box = value.role == "check box";
        let mut val = if is_box { tick(key, val)? } else { val }.to_string();
        if same_value(value.shown(), &val) {
            return Ok(SAME);
        }
        if !value.editable {
            return fail(format!("{} is read-only now and shows {}: CubeMX works it out from other settings, or another one must be set first.", q(&label), q(value.shown())));
        }
        let (name, first) = (label.clone(), value.clone());
        let plain = |label: &str| label.trim_start_matches("* ").to_string(); // the star of a value that has just changed comes and goes
        let mut cell = move |r: &mut Self, e: &El| {
            if plain(&e.row_label) != plain(&name) || !(0..=1).contains(&e.col) {
                return Ok(false);
            }
            let now = r.param(key)?.map_or(first.clone(), |(_, c)| c);
            Ok((e.rect.cy() - now.screen_y).abs() < 6 && e.col == i32::from(!now.shown().is_empty()))
        };
        let hidden = format!("{} exists but could not be scrolled into view.", q(&label));
        let Some(mut at) = self.value_cell(key, &mut cell)? else { return fail(hidden) };
        if is_box {
            self.click_at(at.rect.x + 10, at.rect.cy(), 1)?;
            self.guard_value()?;
        } else {
            let refuses = |r: &mut Self| -> R<bool> { Ok(r.dialogs()?.last().is_some_and(|t| t == PARAMETER_ERROR)) };
            let mut list = false;
            for _ in 0..3 {
                self.click(&at)?;
                let text_here = |r: &mut Self| r.w.focused().is_some_and(|f| f.role == "text" && (f.rect.cy() - at.rect.cy()).abs() < 10 && f.rect.x >= at.rect.x - 5);
                self.until(0.05, |r| Ok(!r.els(&["list item"])?.is_empty() || refuses(r)? || text_here(r)))?;
                if !refuses(self)? {
                    list = !self.els(&["list item"])?.is_empty();
                    break;
                }
                // the old values are wrong: CubeMX says so once more, and only then it takes new ones
                let why = match self.guard_value() {
                    Ok(()) => String::new(),
                    Err(Stop::Fail(why)) if why.starts_with(REFUSED) => why,
                    Err(stop) => return Err(stop),
                };
                (label, value) = self.param(key)?.unwrap_or((label, value));
                if same_value(value.shown(), &val) {
                    return fail(why); // the plan wants the value that is wrong; it may be right after the other lines
                }
                let Some(now) = self.value_cell(key, &mut cell)? else { return fail(hidden) };
                at = now;
            }
            let done = if list { self.pick(&at, &val, true) } else { self.type_cell(key, &mut cell, value.shown(), &val) };
            if matches!(done, Ok(_) | Err(Stop::Fail(_))) {
                self.guard_value()?; // CubeMX's own reason is the better one
            }
            val = done?;
        }
        let shown = |r: &mut Self| -> R<String> { Ok(r.param(key)?.map_or(String::new(), |(_, c)| c.shown().to_string())) };
        if !self.until(1.5, |r| {
            let ok = same_value(&shown(r)?, &val);
            if !r.dialogs()?.is_empty() {
                r.guard_value()?;
                r.seen.clear();
                return Ok(same_value(&shown(r)?, &val));
            }
            Ok(ok)
        })? {
            let now = shown(self)?;
            return fail(format!("{} shows {} after entering {}; CubeMX did not take the value.", q(&label), q(&now), q(&val)));
        }
        Ok(DONE)
    }

    /// The cell of a value. One that CubeMX marks as wrong is no more than a pink cross: then there is only the name before it.
    fn value_cell(&mut self, key: &str, cell: &mut dyn FnMut(&mut Self, &El) -> R<bool>) -> R<Option<El>> {
        let value = self.param(key)?.map(|(_, c)| c);
        let mut at = self.reveal("table cell", value.as_ref(), cell)?;
        if let Some(name) = at.as_mut().filter(|e| e.col == 0) {
            (name.rect.x, name.rect.width) = (name.rect.right(), 32); // its own width is not known
        }
        Ok(at)
    }

    /// The first such cell, also out of view.
    fn cell(&mut self, want: &dyn Fn(&Cell) -> bool) -> R<Option<Cell>> {
        Ok(self.table_rows("")?.into_iter().flatten().find(|c| want(c)))
    }

    /// The first click may open a help box over the foot of the list, which moves the rows: type only when the
    /// cursor is in this very cell.
    fn type_cell(&mut self, key: &str, cell: &mut dyn FnMut(&mut Self, &El) -> R<bool>, old: &str, val: &str) -> R<String> {
        let mut focus = El::default();
        let mut there = false;
        for _ in 0..4 {
            focus = self.w.focused().unwrap_or_default();
            if let Some(at) = self.value_cell(key, cell)? {
                if focus.role == "text" && (focus.rect.cy() - at.rect.cy()).abs() < 10 && focus.rect.x >= at.rect.x - 5 {
                    there = true;
                    break;
                }
                self.click_at(at.rect.x + 16, at.rect.cy(), 1)?;
                if !self.els(&["list item"])?.is_empty() {
                    return self.pick(&at, val, true);
                }
            }
        }
        // no role: a field that is not on the screen any more, such as the name of the project
        if !there && ["", "text"].contains(&focus.role.as_str()) {
            return fail("The cursor went to another field, so nothing was typed.");
        }
        // a small spinner ignores typed digits but obeys the arrow keys
        if let (true, Ok(from), Ok(to)) = (focus.name.contains("Spinner"), old.parse::<i64>(), val.parse::<i64>()) {
            for _ in 0..(to - from).abs().min(200) {
                self.keys(if to > from { "up" } else { "down" })?;
            }
        } else {
            self.overwrite(val)?;
        }
        self.keys("enter")?;
        Ok(val.into())
    }

    /// Row name and value cell for `Name`, `Section > Name`, `Rank 2 > Sampling Time` or `Section > Rank 2 > Name`.
    fn param(&mut self, key: &str) -> R<Option<(String, Cell)>> {
        let rows: Vec<Vec<Cell>> = self.table_rows("")?.into_iter().filter(|r| r.len() == 2).collect();
        let names: Vec<String> = rows.iter().map(|r| r[0].title().to_string()).collect();
        let mut path: Vec<&str> = key.split('>').map(str::trim).collect();
        let name = path.pop().unwrap_or("");
        let is_rank = |i: usize| norm(&names[i]).ends_with("rank"); // 'Rank' or 'Injected Rank', a row that can be folded
        let whole = |i: usize| if is_rank(i) { format!("{} {}", names[i], rows[i][1].shown()) } else { names[i].clone() };
        let is_head = |i: usize| rows[i][1].shown().is_empty() && !rows[i][1].editable;
        let (mut start, mut stop) = (0, rows.len());
        for parent in &path {
            let hits = |test: &dyn Fn(&str) -> bool| (start..stop).filter(|i| test(&norm(&whole(*i)))).collect::<Vec<_>>();
            let mut heads = hits(&|w| w == norm(parent));
            if heads.is_empty() {
                heads = hits(&|w| w.contains(&norm(parent)));
            }
            let head = match heads[..] {
                [head] => head,
                [] => return Ok(None), // it may be on another tab
                _ => {
                    let (offer, sections): (Vec<String>, Vec<&str>) = (heads.iter().map(|i| whole(*i)).collect(), (0..rows.len()).filter(|i| is_head(*i)).map(|i| names[i].as_str()).collect());
                    return fail(format!("{} is not one clear section: {}. Put the section before it, one of {}", q(parent), list(&offer), list(&sections)));
                }
            };
            start = head + 1;
            stop = (start..stop).find(|i| is_head(*i) || is_rank(head) && is_rank(*i)).unwrap_or(stop);
            // a rank is folded at first, and CubeMX may fold a section when a click makes it draw the table anew
            if start == stop {
                return if self.open_row(&rows, head)? { self.param(key) } else { Ok(None) };
            }
        }
        // what a folded section holds counts too: the name may fit a row in there as well
        for i in (start..stop).filter(|i| is_head(*i) && (i + 1 == rows.len() || is_head(i + 1))) {
            if !self.empty.contains(&names[i]) {
                if self.open_row(&rows, i)? {
                    return self.param(key);
                }
                self.empty.insert(names[i].clone());
            }
        }
        let ranks: Vec<String> = (start..stop).filter(|i| is_rank(*i)).map(whole).collect();
        let prefix = if path.is_empty() { String::new() } else { format!("{} > ", path.join(" > ")) };
        let each_rank = format!("{} fits several rows, one for each of {}. Write '{prefix}{} > {name}'", q(name), list(&ranks), ranks.first().map_or("", |r| r));
        let n = norm(name);
        let bare = |t: &str| norm(t.split('(').next().unwrap_or("")); // 'Prescaler (PSC - 16 bits value)'
        let tests: [&dyn Fn(&str) -> bool; 4] = [&|t| norm(t) == n, &|t| bare(t) == n, &|t| norm(t).starts_with(&n), &|t| norm(t).contains(&n)];
        // a row with just this name that takes no value, or one that ST knows and that is not shown: no other one is meant
        let fixed = (start..stop).find(|i| norm(&names[*i]) == n && !rows[*i][1].shown().is_empty()).map(|i| (names[i].clone(), rows[i][1].clone()));
        for (vague, test) in tests.into_iter().enumerate() {
            if vague > 1 && (fixed.is_some() || self.names()?.is_some_and(|st| st.has_param(name))) {
                break;
            }
            let hits: Vec<usize> = (start..stop).filter(|i| rows[*i][1].editable && test(&names[*i])).collect();
            // 'Trigger Event Selection TRGO', not its second one, 'Trigger Event Selection TRGO2'
            let plain = hits.first().map(|i| norm(&names[*i])).filter(|t| !t.ends_with(|c: char| c.is_ascii_digit()));
            let copies = plain.is_some_and(|t| hits[1..].iter().all(|i| norm(&names[*i]).strip_prefix(&t).is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))));
            let in_rank = |i: usize| (start..i).rev().find(|j| is_head(*j) || is_rank(*j)).is_some_and(is_rank);
            if ranks.len() > 1 && hits.iter().any(|i| in_rank(*i)) {
                return fail(each_rank);
            }
            if hits.len() == 1 || copies {
                return Ok(Some((names[hits[0]].clone(), rows[hits[0]][1].clone())));
            }
            if !hits.is_empty() {
                let several: Vec<&str> = hits.iter().map(|i| names[*i].as_str()).collect();
                if !path.is_empty() {
                    return fail(format!("{} fits several rows in {}: {}. Use the full row name.", q(name), q(&path.join(" > ")), list(&several)));
                }
                let sections: Vec<&str> = names.iter().zip(&rows).filter(|(_, r)| !r[1].editable).map(|(n, _)| n.as_str()).chain(["Rank 1", "Rank 2"]).collect();
                return fail(format!("{} fits several rows: {}. Write 'Section > {name}'; sections: {}", q(name), list(&several), list(&sections)));
            }
        }
        // 'Sampling Time' stands in the folded row of a rank
        let Some(first) = ranks.first().filter(|_| fixed.is_none()) else { return Ok(fixed) };
        let found = self.param(&format!("{prefix}{first} > {name}"))?;
        if found.is_some() && ranks.len() > 1 { fail(each_rank) } else { Ok(found) }
    }

    /// Open the folded row of a rank or of a section. False when nothing comes out of it.
    fn open_row(&mut self, rows: &[Vec<Cell>], i: usize) -> R<bool> {
        let same = |r: &Vec<Cell>| r[0].title() == rows[i][0].title() && r[1].shown() == rows[i][1].shown();
        let rank = |r: &Vec<Cell>| norm(r[0].title()).ends_with("rank");
        // on most chips the injected ranks have the same names as the regular ones above them
        let before = rows[..i].iter().filter(|r| same(r)).count();
        // the first click may only move the rows: the box with the help text under them comes or goes
        for _ in 0..2 {
            self.unfold(rows[i][0].title(), &rows[i], before)?;
            // under this rank, not under another one that is open already
            let open = self.until(1.0, |r| {
                let now: Vec<Vec<Cell>> = r.table_rows("")?.into_iter().filter(|r| r.len() == 2).collect();
                let at = (0..now.len()).filter(|i| same(&now[*i])).nth(before);
                Ok(at.and_then(|i| now.get(i + 1)).is_some_and(|r| !(rank(&rows[i]) && rank(r)) && (r[1].editable || !r[1].shown().is_empty())))
            })?;
            if open {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn unfold(&mut self, name: &str, row: &[Cell], before: usize) -> R {
        let (name, shown) = (name.to_string(), row[1].shown().to_string());
        let mut hit = |r: &mut Self, e: &El| -> R<bool> {
            if e.row_label != name || e.col != 0 || !e.value.is_empty() {
                return Ok(false);
            }
            // where the row with this name and value is now: it moves while scrolling
            let y = r.table_rows("")?.iter().filter(|c| c.len() == 2 && c[0].title() == name && c[1].shown() == shown).nth(before).map_or(-1, |c| c[0].screen_y);
            Ok((e.rect.cy() - y).abs() < 6)
        };
        let Some(at) = self.reveal("table cell", Some(&row[0]), &mut hit)? else { return fail(format!("{} could not be scrolled into view.", q(&name))) };
        self.click_at(at.rect.x + 8, at.rect.cy(), 1)
    }

    /// The settings of this tab; the head of a section as 'Section >'.
    fn param_names(&mut self) -> R<Vec<String>> {
        let rows = self.table_rows("")?;
        Ok(rows.iter().filter(|r| r.len() == 2).map(|r| format!("{}{}", r[0].title(), if r[1].editable || !r[1].shown().is_empty() { "" } else { " >" })).collect())
    }

    // ---- pins -----------------------------------------------------------------------------------------------

    fn picture(&mut self) -> R<Picture> {
        self.picture_in(None)
    }

    fn picture_in(&mut self, rect: Option<Rect>) -> R<Picture> {
        self.w.picture_in(rect).map_or_else(|| fail("CubeMX gave no picture of its window."), Ok)
    }

    /// The part of the window (from its corner) where the chip is drawn: left, top, right, bottom.
    fn canvas(&mut self) -> R<[i32; 4]> {
        let (fit, top) = (self.named("push button", "Best fit")?, self.named("toggle button", "Pinout view")?);
        let (Some(fit), Some(top)) = (fit.first(), top.first()) else { return fail("The pinout picture is not on screen.") };
        let w = self.main.rect;
        // on a small screen the row of buttons reaches under the pane beside it, which has the grey of a pin at its edge
        let pane = self.heads()?.map_or(0, |(_, conf)| conf.right() + 10);
        let (fit, top) = (fit.clone(), top.clone());
        Ok([pane.max(fit.rect.x - 74) - w.x, top.rect.bottom() + 6 - w.y, w.width - 32, fit.rect.y - 4 - w.y])
    }

    /// What ST's files say about the chip of the open project.
    fn chip(&mut self) -> R<Chip> {
        let part = self.part();
        if self.chip.as_ref().is_none_or(|c| c.part != part) {
            self.chip = Some(self.w.chip(&part)?);
        }
        Ok(self.chip.clone().unwrap_or_default())
    }

    /// Place of a pin on the screen, from ST's pin number and the drawn chip, and the picture it was found in.
    fn pin_spot(&mut self, pin: &str, fresh: bool) -> R<(Rect, Picture)> {
        self.pin_spot_inner(pin, fresh, true)
    }

    fn pin_spot_inner(&mut self, pin: &str, fresh: bool, allow_fit: bool) -> R<(Rect, Picture)> {
        let chip = self.chip()?;
        let Some(place) = chip.pins.iter().find(|(n, ..)| pin_of(n) == pin).map(|(_, p, _)| p.clone()) else { return fail(no_pin(&chip, pin)) };
        let mut area = self.canvas()?;
        let crop = Rect { x: area[0].max(0), y: area[1].max(0), width: self.main.rect.width - area[0].max(0), height: area[3] - area[1].max(0) };
        let mut img = self.picture_in(Some(crop))?;
        let balls = ball(&place).is_some();
        let qfn = !balls && is_qfn(&chip.package);
        let find_box = |pic: &Picture, a: [i32; 4]| if qfn { qfn_box(pic, a) } else { chip_box(pic, a, balls) };
        let cached = (!fresh).then(|| self.chip_box.as_ref().filter(|(p, a, b, _)| p == &chip.part && *a == area && *b == balls).map(|(.., d)| *d)).flatten();
        let mut drawn = match cached {
            Some(d) => Some(d),
            None => find_box(&img, area),
        };
        let needs_fit = allow_fit && (fresh || drawn.is_none_or(|d| chip_clipped(&chip, area, d, balls, Some(&img))));
        if needs_fit
            && let Some(fit) = self.named("push button", "Best fit")?.into_iter().find(|b| b.is("enabled"))
        {
            self.click(&fit)?;
            self.chip_box = None;
            let (mut prev, mut same, mut settled, mut last) = (None, 0u8, None, None);
            self.until(1.5, |r| {
                let a = r.canvas()?;
                let c = Rect { x: a[0].max(0), y: a[1].max(0), width: r.main.rect.width - a[0].max(0), height: a[3] - a[1].max(0) };
                let pic = r.picture_in(Some(c))?;
                let now = find_box(&pic, a);
                if let Some(d) = now {
                    same = if prev == Some(d) { same.saturating_add(1) } else { 0 };
                    let clipped = chip_clipped(&chip, a, d, balls, Some(&pic));
                    if (!clipped && same >= 1) || same >= 8 {
                        settled = Some((a, d, pic));
                        return Ok(true);
                    }
                    last = Some((a, d, pic));
                } else {
                    same = 0;
                }
                prev = now;
                Ok(false)
            })?;
            if let Some((a, d, pic)) = settled.or(last) {
                (area, drawn, img) = (a, Some(d), pic);
            }
        }
        let Some(drawn) = drawn else { return fail("The chip drawing was not recognised, or it is not on screen.") };
        self.chip_box = Some((chip.part.clone(), area, balls, drawn));
        let drawn = drawn.map(f64::from);
        if pin_pitch(&chip, drawn).is_some_and(|(_, pitch)| pitch < 4.5) && self.widen_drawing()? {
            return self.pin_spot_inner(pin, true, allow_fit); // it was too small to hit
        }
        let at = pin_place(&chip, &place, drawn)?;
        Ok((Rect { x: at.x + self.main.rect.x, y: at.y + self.main.rect.y, ..at }, img))
    }

    /// The titles of the open pin lists in the picture. Pins that share a leg of the chip open theirs side by side.
    fn pin_lists(&mut self) -> R<Option<Vec<El>>> {
        let mut all = self.els(&["label"])?;
        all.retain(|e| e.name.len() < 40 && re!(r"^P[A-Z]\d{1,2}(\D|$)").is_match(&e.name));
        Ok(Some(all).filter(|a| !a.is_empty()))
    }

    /// An open list swallows the first click, and it hides pins by which the place of the chip is measured.
    fn close_pin_list(&mut self) -> R {
        if self.late_pin {
            self.seen.clear();
        }
        if self.pin_lists()?.is_some() {
            let ([x0, y0, ..], w) = (self.canvas()?, self.main.rect);
            self.click_at(x0 + w.x + 30, y0 + w.y + 12, 1)?; // an empty spot closes it; Escape does not
            self.until(1.5, |r| Ok(r.pin_lists()?.is_none()))?;
        }
        Ok(())
    }

    /// The pane beside the drawing gives its room, and `panes` takes it back when it is needed.
    fn widen_drawing(&mut self) -> R<bool> {
        let Some((mode, conf)) = self.heads()?.filter(|(_, conf)| conf.width > 400) else { return Ok(false) };
        let y = if mode != conf { conf.y - 40 } else { conf.y + 100 };
        self.act(Act::Drag { x: conf.right() + 4, y, x2: conf.x + 360, y2: y })?;
        self.widened = false;
        self.chip_box = None;
        self.settle(0.3)?;
        Ok(self.heads()?.is_some_and(|(_, now)| now.width < conf.width))
    }

    /// The place of the pin, its list, and the picture without the list.
    fn open_pin_list(&mut self, pin: &str) -> R<(Rect, Vec<El>, Picture)> {
        let mut open = None;
        for attempt in 0..2 {
            self.close_pin_list()?;
            let (mut at, mut before) = self.pin_spot(pin, attempt > 0)?;
            if self.late_pin || attempt > 0 {
                // A list that opened late after an earlier timeout must be closed before clicking again
                // and must not be left in `before` or taken for the next click's list.
                self.seen.clear();
                if self.pin_lists()?.is_some() {
                    self.close_pin_list()?;
                    self.chip_box = None;
                    (at, before) = self.pin_spot(pin, false)?;
                }
            }
            self.click_at(at.cx(), at.cy(), 1)?;
            open = self.wait(3.0, |r| {
                let Some(lists) = r.pin_lists()? else { return Ok(None) };
                if let Some(title) = lists.iter().find(|e| pin_of(&e.name) == pin) {
                    let mut items = r.els(&["list item"])?;
                    items.retain(|e| e.rect.x <= title.rect.x && title.rect.x <= e.rect.right()); // x of a title is the middle of its list
                    return Ok((!items.is_empty()).then_some((lists, Some(items))));
                }
                Ok(Some((lists, None)))
            })?;
            if let Some((_, Some(items))) = open {
                self.late_pin = false;
                return Ok((at, items, before));
            }
            if open.is_none() {
                self.late_pin = true;
                self.settle(0.15)?;
            }
        }
        self.close_pin_list()?;
        fail(open.map_or(format!("Clicking {pin} did not open its list."), |(other, _)| format!("The click on {pin} opened the list of {}, so nothing was chosen.", other[0].name)))
    }

    /// Click the pin and choose from the list that CubeMX draws inside the picture.
    fn pin_menu(&mut self, pin: &str, choice: &str) -> R<Status> {
        self.tab("Pinout & Configuration")?;
        let mut narrowed = false;
        let (at, items, index, img, x0, y0, y1, x, y, vis_l, vis_r) = loop {
            let (at, items, before) = self.open_pin_list(pin)?;
            let index = match pin_function(&items.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), choice) {
                Ok(i) => i as i32,
                Err(why) => {
                    self.close_pin_list()?;
                    return fail(why);
                }
            };
            let [x0, y0, _, y1] = self.canvas()?;
            // The list's own coordinates are canvas units, not screen points. In the picture it is what is new since the click;
            // it may lie over the edge of the drawing, and side-by-side lists of a shared leg can flip left behind the pane edge.
            let all = self.els(&["list item"])?;
            let titles = self.pin_lists()?.unwrap_or_default();
            let first_x = all.iter().map(|e| e.rect.x).min().unwrap_or(0);
            let last_right = all.iter().chain(&titles).map(|e| e.rect.right()).max().unwrap_or(0);
            let min_w = all.iter().map(|e| e.rect.width).min().unwrap_or(40);
            let right = self.main.rect.width;
            let crop = Rect { x: x0.max(0), y: y0.max(0), width: right - x0.max(0), height: y1 - y0.max(0) };
            let img = self.picture_in(Some(crop))?;
            // of a list that flipped to the left only a strip can be in view: first there is more room, then a strip will do
            let run = (min_w - 4).clamp(24, if narrowed { STRIP } else { 90 });
            let Some((lx, rx, top)) = new_row(&before, &img, [x0, y0, right, y1], run) else {
                self.close_pin_list()?;
                if !narrowed {
                    narrowed = true;
                    self.widen_drawing()?;
                    continue;
                }
                return fail(format!("The list of {pin} was not recognised in the picture."));
            };
            // Anchor from the intact edge: left unless flipped left behind x0 while right edge is still inside the window.
            let x = if lx > x0 + 2 || rx >= right - 2 {
                lx + 2 + items[0].rect.x - first_x
            } else {
                rx - 2 - (last_right - items[0].rect.x)
            };
            let y = top + 20;
            let item_w = titles.iter().find(|t| pin_of(&t.name) == pin).map_or(items[0].rect.width, |t| items[0].rect.width.max(t.rect.right() - items[0].rect.x));
            let (vis_l, vis_r) = (x.max(x0 + 2), (x + item_w).min(right - 2));
            if vis_r - vis_l < item_w.min(STRIP) {
                self.close_pin_list()?;
                if !narrowed && self.widen_drawing()? {
                    narrowed = true;
                    continue;
                }
                return fail(format!("The list of {pin} is cut off by the edge of the window."));
            }
            break (at, items, index, img, x0, y0, y1, x, y, vis_l, vis_r);
        };
        let (b0, b1) = (vis_l + 2, (vis_l + 20).min(vis_r - 2));
        let view = (y..y1).find(|yy| b0 < b1 && (b0..b1).all(|xx| img.at(xx, *yy).iter().all(|c| *c < 130))).unwrap_or(y1) - y;
        let (ticks, row) = list_row(index, items.len() as i32, view);
        let y = y + row;
        let click_x = if x >= x0 + 2 { (x + 40).min(vis_r - 4) } else { (vis_l + vis_r) / 2 };
        let (sample_x, sample_y) = if x >= x0 + 2 { (x + 6, y) } else { (click_x, (y - 7).max(y0)) };
        let img = if ticks > 0 {
            self.scroll(click_x + self.main.rect.x, y + self.main.rect.y, ticks)?;
            self.settle(0.1)?;
            self.picture_in(Some(Rect { x: (sample_x - 2).max(0), y: (sample_y - 2).max(0), width: 6, height: 6 }))?
        } else {
            img
        };
        if img.at(sample_x, sample_y).iter().any(|c| *c < 225) {
            self.close_pin_list()?; // the current function is shaded
            return Ok(SAME);
        }
        self.click_at(click_x + self.main.rect.x, y + self.main.rect.y, 1)?;
        self.guard(&[])?;
        let taken = |r: &mut Self| -> R<bool> {
            let w = r.main.rect;
            let spot = Rect { x: (at.x - w.x).max(0), y: (at.y - w.y).max(0), width: at.width + 1, height: at.height + 1 };
            let img = r.picture_in(Some(spot))?;
            Ok((at.x..=at.right()).any(|x| (at.y..=at.bottom()).any(|y| in_use(img.at(x - w.x, y - w.y)))))
        };
        if norm(choice) != "resetstate" && !self.until(1.5, taken)? {
            self.seen.clear();
            self.close_pin_list()?;
            return fail(format!("{pin} did not take {choice}."));
        }
        Ok(DONE)
    }

    fn op_pin(&mut self, step: &Step) -> R {
        let (pin, func) = pin_wish(&self.chip().unwrap_or_default(), step);
        if !func.is_empty() {
            let redo = Step { id: self.s.id(), ..step.clone() };
            let placed = step.rank == PLACED;
            self.todo(&format!("pin {pin}={func}"), Some(&redo), &mut |r| {
                if !(placed && r.is_placed(&pin, &func)?) {
                    return r.pin_menu(&pin, &func);
                }
                // by the mode in this very plan, or was it there before?
                // ponytail: by peripheral, so another mode of the same one counts too; keep the pins of the file at the start if that matters
                Ok(if r.s.modes_set.iter().any(|ip| check::is_of(&func.to_uppercase(), ip)) { DONE } else { SAME })
            })?;
            if self.first_failed(step) {
                return Ok(());
            }
        }
        for (key, val) in &step.opts {
            if norm(key) == "context" && !func.is_empty() && !func.to_uppercase().starts_with("GPIO") {
                continue; // it follows its peripheral and has no choice of its own
            }
            let redo = Step { id: self.s.id(), target: pin.clone(), opts: vec![(key.clone(), val.clone())], ..step.clone() };
            self.todo(&format!("pin {pin}: {key}={val}"), Some(&redo), &mut |r| r.set_gpio(&pin, key, val))?;
        }
        Ok(())
    }

    /// Has the mode of the peripheral put the signal on this pin? One look at the list of its pins.
    fn is_placed(&mut self, pin: &str, func: &str) -> R<bool> {
        self.open_page("GPIO")?;
        let conf = self.panes()?.1;
        let tabs = self.all("", |e| e.role == "page tab" && e.rect.x > conf.x - 10 && e.rect.y > conf.y && check::is_of(func, &e.name))?;
        if let Some(tab) = tabs.first().filter(|t| !t.is("selected")) {
            self.tab(&tab.name)?;
            self.until(0.3, |r| Ok(!r.gpio_row(pin)?.is_empty()))?;
        }
        Ok(self.gpio_shows(pin, "Signal on Pin")? == func)
    }

    fn gpio_row(&mut self, pin: &str) -> R<Vec<(String, String)>> {
        let rows = self.table_rows("Pin Name")?;
        Ok(rows.iter().find(|r| pin_of(r[0].label()) == pin).map(|r| r.iter().map(|c| (c.col_header.clone(), c.read().to_string())).collect()).unwrap_or_default())
    }

    fn gpio_shows(&mut self, pin: &str, col: &str) -> R<String> {
        Ok(self.gpio_row(pin)?.into_iter().find(|(k, _)| k == col).map(|(_, v)| v).unwrap_or_default())
    }

    fn set_gpio(&mut self, pin: &str, key: &str, val: &str) -> R<Status> {
        self.open_page("GPIO")?;
        self.share_room()?;
        if self.gpio_row(pin)?.is_empty() {
            let conf = self.panes()?.1;
            for t in self.all("", |e| e.role == "page tab" && e.rect.x > conf.x - 10 && e.rect.y > conf.y && norm(&e.name) != "nvic")? {
                self.tab(&t.name)?;
                if self.until(0.3, |r| Ok(!r.gpio_row(pin)?.is_empty()))? {
                    break;
                }
            }
        }
        let row = self.gpio_row(pin)?;
        if row.is_empty() {
            return fail(format!("{pin} is not in the GPIO list; give it a function first."));
        }
        let (mut col, mut val) = gpio_words(key, val);
        if norm(key) == "context" {
            let names = ["Free", "Cortex-M33 secure", "Cortex-M33 non secure"];
            val = names[context_of(&names, &val)?].into();
            col = row.iter().map(|(k, _)| k.clone()).find(|k| k.starts_with("Pin Context")).unwrap_or(col); // the heading is spelt differently
        }
        if same_value(&self.gpio_shows(pin, &col)?, &val) {
            return Ok(SAME);
        }
        let name = self.cell(&|c| c.col_header == "Pin Name" && pin_of(c.label()) == pin)?;
        let hit = self.reveal("table cell", name.as_ref(), &mut |_, e| Ok(e.role == "table cell" && e.col_header == "Pin Name" && pin_of(&e.name) == pin))?;
        let Some(at) = hit else { return fail(format!("{pin} could not be scrolled into view.")) };
        self.select_row(&at)?;
        self.until(1.0, |r| Ok(!r.named("combo box", "GPIO mode")?.is_empty() || !r.named("label", "User Label")?.is_empty()))?;
        if col == "User Label" {
            self.type_label(&val)?;
        } else {
            let want: String = norm(&col).chars().take(18).collect();
            let form = self.reveal("combo box", None, &mut |_, e| Ok(e.role == "combo box" && norm(&e.name).chars().take(18).eq(want.chars())))?;
            let Some(form) = form else {
                let has: Vec<&str> = row.iter().filter(|(_, v)| !v.is_empty() && v != "n/a").map(|(k, _)| k.as_str()).collect();
                return fail(format!("{pin} has no setting {}. It has: {}", q(key), list(&has)));
            };
            val = self.pick_of(&form, &val)?;
        }
        self.guard_value()?;
        if !self.until(1.0, |r| Ok(same_value(&r.gpio_shows(pin, &col)?, &val)))? {
            let shown = self.gpio_shows(pin, &col)?;
            return fail(format!("{pin} {col} shows {} after entering {}.", q(&shown), q(&val)));
        }
        Ok(DONE)
    }

    /// Select this row of a table, by its first cell, and no other one: then the form under the table is that of this row.
    fn select_row(&mut self, at: &El) -> R {
        let alone = |r: &mut Self| -> R<bool> { Ok(r.table_rows(&at.col_header)?.iter().filter(|c| c[0].selected).map(|c| c[0].title()).eq([at.name.as_str()])) };
        if !alone(self)? {
            self.click(at)?;
            if !self.until(1.0, alone)? {
                return fail(format!("{} could not be selected in its table.", at.name));
            }
        }
        Ok(())
    }

    /// The label field rebuilds the table on every key; replace the whole text in one edit, falling back to letter by letter.
    fn type_label(&mut self, val: &str) -> R {
        let label = self.reveal("combo box", None, &mut |_, e| Ok(e.role == "label" && norm(&e.name) == "userlabel"))?;
        let Some(label) = label else { return fail("The User Label field is not on screen.") };
        let field = |r: &mut Self| -> R<Option<El>> { Ok(r.els(&["text"])?.into_iter().find(|e| (e.rect.cy() - label.rect.cy()).abs() < 14 && e.rect.x > label.rect.right())) };
        let Some(at) = self.wait(1.0, field)? else { return fail("The User Label field went away while typing.") };
        self.click(&at)?;
        let pasted = match self.act(Act::Paste(val.into())) {
            Ok(()) => self.until(0.6, |r| Ok(field(r)?.is_some_and(|e| e.value == val)))?,
            Err(Stop::Fail(_)) => false,
            Err(stop) => return Err(stop),
        };
        if !pasted {
            for _ in 0..3 {
                let Some(at) = self.wait(1.0, field)? else { return fail("The User Label field went away while typing.") };
                self.click(&at)?;
                self.keys("ctrl+a")?;
                let mut good = true;
                for (i, c) in val.char_indices() {
                    self.write(&c.to_string())?;
                    let so_far = &val[..i + c.len_utf8()];
                    good = self.until(0.4, |r| Ok(field(r)?.is_some_and(|e| e.value == so_far)))?;
                    if !good {
                        break;
                    }
                }
                if good {
                    break;
                }
            }
        }
        self.keys("enter")
    }

    // ---- DMA and interrupts -----------------------------------------------------------------------------------

    /// Did the start of a line fail? Then its options cannot work.
    fn first_failed(&mut self, step: &Step) -> bool {
        let Some(last) = self.receipts.last_mut().filter(|r| r.status == BAD) else { return false };
        if !step.opts.is_empty() {
            last.message += " The options of this line were not tried.";
        }
        true
    }

    /// U5, H5 and other chips with GPDMA have no DMA table: each request gets a channel with a page tab of its own. What
    /// CubeMX sets by itself in a DMA table is set here too: direction, increment in the memory, size, interrupt.
    fn op_gpdma(&mut self, step: &Step) -> R {
        let (req, context) = (step.target.clone(), step.opt("context").map(String::from));
        if let Some(c) = &context {
            let n = self.s.id();
            self.one_line(n, "GPDMA1", "Context", c, "")?;
        }
        let mut n = 0;
        self.todo(&format!("dma {req}"), Some(step), &mut |r| {
            r.open_page("GPDMA1")?;
            let (channel, status) = r.gpdma_channel(&req)?;
            n = channel;
            Ok(status)
        })?;
        if self.first_failed(step) {
            return Ok(());
        }
        if step.opt("direction").is_none() && !is_sw_dma(&req) && feeds(&req).is_none() {
            self.receipts.push(Receipt { step: format!("dma {req}: Peripheral To Memory assumed. If the memory feeds it, add Direction=Memory To Peripheral"), status: "ok", message: String::new() });
        }
        for (key, val) in gpdma_settings(step) {
            self.todo(&format!("dma {req}: CH{n} > {key}={val}"), Some(step), &mut |r| {
                r.open_page("GPDMA1")?;
                r.one_setting(&format!("CH{n} > {key}"), &val)
            })?;
        }
        let target = format!("GPDMA1 Channel {n} global interrupt");
        let id = self.s.id();
        self.op_irq(&Step { id, kind: "irq".into(), line: format!("irq {target}"), target, opts: context.map(|c| ("context".into(), c)).into_iter().collect(), ..Default::default() })
    }

    /// The channel that has this request, or the lowest free one with it.
    fn gpdma_channel(&mut self, req: &str) -> R<(u32, Status)> {
        let req_ui = if is_sw_dma(req) { "SoftWare" } else { req };
        let tabs: Vec<String> = self.els(&["page tab"])?.into_iter().map(|t| t.name).filter(|t| is_channel(t)).collect();
        for tab in tabs {
            self.tab(&tab)?;
            if self.wait(1.0, |r| r.param("Request"))?.is_some_and(|(_, c)| norm(c.shown()) == norm(req_ui)) {
                return Ok((tab[2..].parse().unwrap_or(0), SAME));
            }
        }
        for n in 0..16 {
            let key = format!("Channel {n}");
            let Some(free) = self.mode_control(&key, "", true)?.filter(|e| e.is("enabled") && norm(&e.value) == "disable") else { continue };
            self.set_mode(free, &key, "Standard Request Mode")?;
            let done = match self.until(2.0, |r| r.tab(&format!("CH{n}"))) {
                Ok(true) => self.set_param("Request", req_ui),
                Ok(false) => fail(format!("CubeMX shows no settings for channel {n}.")),
                Err(stop) => Err(stop),
            };
            if let Err(Stop::Fail(why)) = done {
                if let Some(taken) = self.mode_control(&key, "", true)? {
                    self.set_mode(taken, &key, "Disable")?;
                }
                return fail(format!("{why} The peripheral of a request must be on first."));
            }
            return done.map(|_| (n, DONE));
        }
        fail("Every channel of GPDMA1 is in use.")
    }

    fn op_dma(&mut self, step: &Step) -> R {
        if self.chip().is_ok_and(|c| c.gpdma) {
            return self.op_gpdma(step);
        }
        let req = step.target.clone();
        let ip = req.split(['/', '_']).next().unwrap_or("").to_string(); // 'ADC1/ADC2', 'TIM3_CH4/UP'
        self.todo(&format!("dma {req}"), Some(step), &mut |r| r.add_dma(&ip, &req))?;
        if self.first_failed(step) {
            return Ok(());
        }
        for (key, val) in dma_settings(step) {
            self.todo(&format!("dma {req}: {key}={val}"), Some(step), &mut |r| {
                r.open_page(&ip)?;
                r.tab("DMA Settings")?;
                r.set_dma(&req, &key, &val)
            })?;
        }
        Ok(())
    }

    /// The row of this request, also out of view; empty when there is none.
    fn dma_cells(&mut self, req: &str) -> R<Vec<Cell>> {
        Ok(self.table_rows("DMA Request")?.into_iter().find(|r| norm(r[0].title()) == norm(req)).unwrap_or_default())
    }

    /// The first cell of this request, scrolled into view.
    fn dma_row(&mut self, req: &str) -> R<El> {
        let cells = self.dma_cells(req)?;
        let Some(first) = cells.first() else { return fail(format!("There is no DMA row for {req}.")) };
        let hit = self.reveal("table cell", Some(first), &mut |_, e| Ok(e.role == "table cell" && e.col_header == "DMA Request" && norm(&e.name) == norm(req)))?;
        hit.map_or_else(|| fail(format!("{req} could not be scrolled into view.")), Ok)
    }

    fn add_dma(&mut self, ip: &str, req: &str) -> R<Status> {
        self.open_page(ip)?;
        if !self.tab("DMA Settings")? {
            return fail(format!("{ip} has no DMA Settings tab."));
        }
        if !self.dma_cells(req)?.is_empty() {
            return Ok(SAME);
        }
        // the row may be there, left by a try that stopped
        if self.dma_cells("Select")?.is_empty() {
            let Some(add) = self.reveal("combo box", None, &mut |_, e| Ok(e.role == "push button" && e.name == "Add"))? else { return fail("The DMA Add button is not on screen.") };
            self.click(&add)?;
            if !self.until(1.0, |r| Ok(!r.dma_cells("Select")?.is_empty()))? {
                return fail("Add did not create a DMA row.");
            }
        }
        let cell = self.dma_row("Select")?;
        self.pick(&cell, req, false)?;
        self.guard(&[])?;
        if !self.until(1.0, |r| Ok(!r.dma_cells(req)?.is_empty()))? {
            return fail(format!("The DMA request did not become {}.", q(req)));
        }
        Ok(DONE)
    }

    fn set_dma(&mut self, req: &str, key: &str, val: &str) -> R<Status> {
        let row = self.dma_row(req)?;
        self.select_row(&row)?;
        let conf = self.panes()?.1;
        let cells = self.dma_cells(req)?;
        // a form that was scrolled down has its first settings over the table
        let below = self.all("", |e| e.role == "combo box" && (e.rect.y > row.rect.bottom() || e.is("hidden") && e.name != "FindPeripheralComboBox"))?;
        let column = cells.iter().find(|c| norm(&c.col_header) == norm(key));
        let hit = if let Some(c) = column {
            self.reveal("table cell", column, &mut |_, e| Ok(e.role == "table cell" && e.col == c.col && norm(&e.row_label) == norm(req)))?
        } else if below.iter().any(|e| norm(&e.name) == norm(key)) {
            self.reveal("combo box", None, &mut |_, e| Ok(e.role == "combo box" && norm(&e.name) == norm(key)))?
        } else {
            let has: Vec<&str> = cells.iter().map(|c| c.col_header.as_str()).chain(below.iter().map(|e| e.name.as_str())).collect();
            return fail(format!("DMA has no {}. It has: {}", q(key), list(&has)));
        };
        let Some(cell) = hit else { return fail(format!("DMA {key} could not be scrolled into view.")) };
        let shown = |r: &mut Self| -> R<String> {
            if column.is_none() {
                return Ok(r.all("", |e| e.role == "combo box" && e.rect.y > conf.bottom() && norm(&e.name) == norm(key))?.first().map_or(String::new(), |e| e.value.clone()));
            }
            Ok(r.dma_cells(req)?.iter().find(|c| norm(&c.col_header) == norm(key)).map_or(String::new(), |c| c.title().to_string()))
        };
        if same_value(&shown(self)?, val) {
            return Ok(SAME);
        }
        let choice = self.pick(&cell, val, false)?;
        self.guard(&[])?;
        if !self.until(1.0, |r| Ok(same_value(&shown(r)?, &choice)))? {
            let now = shown(self)?;
            return fail(format!("DMA {key} shows {} instead of {}.", q(&now), q(&choice)));
        }
        Ok(DONE)
    }

    fn op_irq(&mut self, step: &Step) -> R {
        let name = step.name().to_string();
        let state = if step.func().is_empty() { "on" } else { step.func() }.to_string();
        let context = step.opt("context").unwrap_or("").to_string();
        self.nvic.clear();
        self.todo(&format!("irq {name}{}", if is_off(&state) { "=off" } else { "" }), Some(step), &mut |r| {
            r.nvic = r.nvic_page(&name, &context)?;
            r.set_irq(&name, &state)
        })?;
        for (key, col) in [("priority", "Preemption Priority"), ("subpriority", "Sub Priority")] {
            if let Some(val) = step.opt(key).map(String::from) {
                self.todo(&format!("irq {name}: {key}={val}"), Some(step), &mut |r| {
                    if r.nvic.is_empty() {
                        r.nvic = r.nvic_page(&name, &context)?;
                    }
                    r.set_irq_priority(&name, col, &val)
                })?;
            }
        }
        Ok(())
    }

    fn trustzone_on(&mut self) -> R<bool> {
        self.tab("Pinout & Configuration")?;
        Ok(!self.all("", |e| e.role == "radio button" && e.name.ends_with("[Cortex-M33 non secure]"))?.is_empty())
    }

    /// TrustZone projects have two interrupt pages; use the one that lists this interrupt.
    fn nvic_page(&mut self, name: &str, context: &str) -> R<String> {
        if !self.trustzone_on()? {
            return Ok("NVIC".into());
        }
        let pages = ["NVIC_NS", "NVIC_S"];
        if !context.is_empty() {
            return Ok(pages[context_of(&["Cortex-M33 non secure", "Cortex-M33 secure"], context)?].into());
        }
        for p in pages {
            self.open_page(p)?;
            match self.find_irq(name) {
                Err(Stop::Fail(_)) => {}
                Err(stop) => return Err(stop),
                Ok(_) => return Ok(p.into()),
            }
        }
        fail(format!("{} is on none of {}; its peripheral must be switched on first.", q(name), list(&pages)))
    }

    fn find_irq(&mut self, name: &str) -> R<Vec<Cell>> {
        let mut rows = self.table_rows("Preemption Priority")?;
        if rows.is_empty() {
            rows = self.table_rows("NVIC Interrupt Table")?;
        }
        if rows.is_empty() {
            return fail("The interrupt table is not on screen.");
        }
        if let Some(line) = exti_wanted(name)
            && let Some(row) = rows.iter().find(|r| covers_exti(r[0].label(), line))
        {
            return Ok(row.clone());
        }
        let at = best(&rows.iter().map(|r| r[0].label()).collect::<Vec<_>>(), name)?;
        Ok(rows.swap_remove(at))
    }

    fn set_irq(&mut self, name: &str, state: &str) -> R<Status> {
        let page = self.nvic.clone();
        self.open_page(&page)?;
        let row = self.find_irq(name)?;
        let want = tick(name, state)?;
        let ticked = |row: &[Cell]| row.get(1).is_some_and(|c| c.checked_state == want);
        if ticked(&row) {
            return Ok(SAME);
        }
        let label = row[0].label().to_string();
        let hit = self.reveal("table cell", row.get(1), &mut |_, e| Ok(e.role == "check box" && e.row_label == label))?;
        let Some(at) = hit else { return fail(format!("{} could not be scrolled into view.", q(&label))) };
        for _ in 0..2 {
            // the first click on another row may only select it
            self.click(&at)?;
            self.guard(&[])?;
            if self.until(1.0, |r| Ok(ticked(&r.find_irq(&label)?)))? {
                return Ok(DONE);
            }
        }
        fail(format!("{} did not change; it may be forced by another setting.", q(&label)))
    }

    fn set_irq_priority(&mut self, name: &str, col: &str, val: &str) -> R<Status> {
        let page = self.nvic.clone();
        self.open_page(&page)?;
        let shown = |r: &mut Self| -> R<String> { Ok(r.find_irq(name)?.iter().find(|c| c.col_header == col).map_or(String::new(), |c| c.read().to_string())) };
        if same_value(&shown(self)?, val) {
            return Ok(SAME);
        }
        let row = self.find_irq(name)?;
        let label = row[0].label().to_string();
        let hit = self.reveal("table cell", row.iter().find(|c| c.col_header == col), &mut |_, e| Ok(e.col_header == col && e.row_label == label))?;
        let Some(at) = hit else { return fail(format!("{} could not be scrolled into view.", q(&label))) };
        self.pick(&at, val, false)?;
        self.guard(&[])?;
        if !self.until(1.0, |r| Ok(same_value(&shown(r)?, val)))? {
            let now = shown(self)?;
            return fail(format!("{} {col} shows {} instead of {}.", q(&label), q(&now), q(val)));
        }
        Ok(DONE)
    }

    // ---- FreeRTOS -----------------------------------------------------------------------------------------------

    fn op_rtos(&mut self, which: usize, column: &str, step: &Step) -> R {
        self.todo(&format!("{} {}", step.kind, step.target), Some(step), &mut |r| r.rtos_item(which, column, step))
    }

    fn rtos_row(&mut self, column: &str, name: &str) -> R<Vec<(String, String)>> {
        let rows = self.table_rows(column)?;
        Ok(rows.iter().find(|r| r[0].label() == name).map(|r| r.iter().map(|c| (c.col_header.clone(), c.label().to_string())).collect()).unwrap_or_default())
    }

    /// Add a task or queue, or edit the one that has this name already.
    fn rtos_item(&mut self, which: usize, column: &str, step: &Step) -> R<Status> {
        let name = step.target.clone();
        let mut want = vec![(column.to_string(), name.clone())];
        for (k, v) in &step.opts {
            let v = v.clone();
            want.push(match norm(k).as_str() {
                "stack" => ("Stack Size (Words)".into(), v),
                "entry" => ("Entry Function".into(), v),
                "size" | "items" => ("Queue Size".into(), v),
                "item" | "type" => ("Item Size".into(), v),
                "priority" if !v.to_lowercase().starts_with("ospriority") => ("Priority".into(), format!("osPriority{}", v.replace(' ', ""))),
                "priority" => ("Priority".into(), v),
                _ => (k.clone(), v),
            });
        }
        let holds = |have: &[(String, String)]| !have.is_empty() && want.iter().all(|(k, v)| have.iter().any(|(h, x)| h == k && same_value(x, v)));
        self.open_page("FREERTOS")?;
        self.tab("Tasks and Queues")?;
        let have = self.rtos_row(column, &name)?;
        if holds(&have) {
            return Ok(SAME);
        }
        if !have.is_empty() {
            let at = self.cell(&|c| c.col_header == column && c.label() == name)?;
            let hit = self.reveal("table cell", at.as_ref(), &mut |_, e| Ok(e.role == "table cell" && e.name == name && e.col_header == column))?;
            let Some(at) = hit else { return fail(format!("{} could not be scrolled into view.", q(&name))) };
            self.click_at(at.rect.cx(), at.rect.cy(), 2)?;
            self.settle(0.03)?;
        } else {
            let mut adds = self.named("push button", "Add")?;
            if let Some(add) = adds.get(which).filter(|a| a.is("hidden")) {
                self.show(Act::Show(add.rect))?;
                adds = self.named("push button", "Add")?;
            }
            let Some(add) = adds.get(which).filter(|a| adds.len() >= 2 && !a.is("hidden")) else { return fail("The FreeRTOS Add buttons are not on screen; enable FREERTOS Interface first.") };
            let add = add.clone();
            self.click(&add)?;
        }
        let kind = column.split(' ').next().unwrap_or("").to_string();
        let Some(title) = self.wait(2.0, |r| Ok(r.dialogs()?.into_iter().find(|t| t.contains(&kind))))? else { return fail(format!("The {kind} dialog did not open.")) };
        for (key, val) in &want {
            let label = self.all(&title, |e| e.role == "label" && norm(&e.name) == norm(key))?.into_iter().next();
            let field = match &label {
                Some(l) => self.all(&title, |e| ["text", "combo box"].contains(&e.role.as_str()) && (e.rect.y - l.rect.y).abs() < 6)?.into_iter().next(),
                None => None,
            };
            let Some(field) = field else {
                self.press_in(&title, "Cancel")?;
                return fail(format!("A {} has no {}.", kind.to_lowercase(), q(key)));
            };
            if same_value(&field.value, val) {
                continue;
            }
            if field.role == "combo box" {
                self.pick_of(&field, val)?;
            } else {
                self.click(&field)?;
                self.overwrite(val)?;
                self.settle(0.03)?;
            }
        }
        self.press_in(&title, "OK")?;
        self.guard(&[])?;
        if !self.until(1.5, |r| Ok(holds(&r.rtos_row(column, &name)?)))? {
            let now = self.rtos_row(column, &name)?;
            return fail(format!("{kind} {} reads {now:?} after OK.", q(&name)));
        }
        Ok(DONE)
    }

    fn press_in(&mut self, title: &str, button: &str) -> R {
        let Some(b) = self.all(title, |e| e.role == "push button" && norm(&e.name) == norm(button))?.into_iter().next() else { return fail(format!("{} has no button {}.", q(title), q(button))) };
        self.click(&b)
    }

    // ---- clock ---------------------------------------------------------------------------------------------------

    /// Nearest control of that role. `dx` is between left edges, because labels are much wider than their text.
    fn near(&mut self, at: &El, role: &str, dx: (i32, i32), dy: (i32, i32)) -> R<Option<El>> {
        let far = |e: &El| (e.rect.x - at.rect.x, e.rect.cy() - at.rect.cy());
        let got = self.all("", |e| e.role == role && (dx.0..=dx.1).contains(&far(e).0) && (dy.0..=dy.1).contains(&far(e).1))?;
        Ok(got.into_iter().min_by_key(|e| far(e).0.abs() + far(e).1.abs()))
    }

    fn label(&mut self, name: &str) -> R<Option<El>> {
        Ok(self.all("", |e| e.role == "label" && e.name == name)?.into_iter().next())
    }

    fn op_clock(&mut self, step: &Step) -> R {
        let opt = |k: &str| step.opt(k).filter(|v| !v.is_empty()).map(String::from);
        self.todo("clock page", None, &mut |r| {
            r.tab("Clock Configuration")?;
            r.guard(NO_SOLVER)?;
            if !r.until(8.0, |r| Ok(r.label("System Clock Mux")?.is_some()))? {
                return fail("The clock tree is not on screen.");
            }
            r.guard(NO_SOLVER)?;
            r.mend_units()?;
            Ok("ok")
        })?;
        if let Some(r) = self.receipts.pop().filter(|r| r.status == BAD) {
            return fail(r.message);
        }
        for osc in ["hse", "lse"] {
            if let Some(val) = opt(osc) {
                let osc = osc.to_uppercase();
                self.todo(&format!("clock {osc} input={val}"), Some(step), &mut |r| r.set_input(&osc, &val))?;
            }
        }
        let pll = opt("pll").or_else(|| opt("pllsource"));
        if let Some(pll) = &pll {
            self.todo(&format!("clock PLL source={pll}"), Some(step), &mut |r| r.set_mux(&["PLL Source Mux", "PLL1 Source Mux"], pll))?;
        }
        if let Some(rtc) = opt("rtc") {
            self.todo(&format!("clock RTC source={rtc}"), Some(step), &mut |r| r.set_mux(&["RTC Clock Mux", "RTC/LCD Source Mux"], &rtc))?;
        }
        let (hclk, sysclk) = (opt("hclk").map(|v| mhz(&v)), opt("sysclk").map(|v| mhz(&v)));
        let goal = hclk.clone().or(sysclk.clone());
        let mut source = opt("source").or_else(|| opt("sysclksource")).or(pll.as_ref().map(|_| "PLLCLK".to_string()));
        let free = source.is_none(); // the plan names no source, so any that gives the frequency will do
        let big = !self.pll1()?.is_empty();
        if free && big && let Some(goal) = &goal && !self.hclk_field()?.is_some_and(|f| same_value(&f.value, goal)) {
            source = Some("PLLCLK".into());
        }
        if let Some(source) = &source {
            let to = if norm(source).starts_with("pll") { "PLLCLK" } else { source.as_str() };
            self.todo(&format!("clock system source={source}"), Some(step), &mut |r| r.set_mux(&["System Clock Mux"], to))?;
        }
        self.mend_units()?; // it can also happen a moment after the page opened
        let big = big || !self.pll1()?.is_empty();
        if let Some(h) = &hclk
            && (sysclk.is_some() || big)
        {
            let ratio = sysclk.as_ref().unwrap_or(h).parse::<f64>().unwrap_or(0.0) / h.parse::<f64>().unwrap_or(1.0);
            self.todo(&format!("clock AHB prescaler=/{ratio}"), Some(step), &mut |r| r.set_ahb(&format!("/ {ratio}")))?;
        }
        if let Some(goal) = &goal {
            if big {
                // big trees (H7, U5): the built-in search takes a minute and may move the AHB prescaler
                if source.as_ref().is_none_or(|s| norm(s).starts_with("pll")) {
                    let to = sysclk.as_ref().unwrap_or(goal).clone();
                    self.todo(&format!("clock PLL1 dividers for {to} MHz"), Some(step), &mut |r| r.set_pll(to.parse().map_err(|_| format!("{} is not a frequency.", q(&to)))?))?;
                }
                self.todo(&format!("clock HCLK={goal}"), Some(step), &mut |r| r.check_hclk(goal))?;
                self.todo("clock APB prescalers within limits", Some(step), &mut |r| r.fix_apb())?;
            } else {
                self.todo(&format!("clock HCLK={goal}"), Some(step), &mut |r| r.set_hclk(goal, free))?;
            }
        }
        if let (Some(s), Some(_)) = (&sysclk, &hclk) {
            self.todo(&format!("clock SYSCLK={s}"), Some(step), &mut |r| match r.sysclk_box()? {
                Some(at) if same_value(&at.value, s) => Ok(SAME),
                at => fail(format!("SYSCLK shows {} instead of {s}.", at.map_or("nothing".into(), |a| a.value))),
            })?;
        }
        const CLOCK_KEYS: &[&str] = &["hse", "lse", "pll", "pllsource", "rtc", "hclk", "sysclk", "source", "sysclksource"];
        for (key, val) in &step.opts {
            if CLOCK_KEYS.contains(&norm(key).as_str()) {
                continue;
            }
            self.todo(&format!("clock {key}={val}"), Some(step), &mut |r| r.set_periph_mux(key, val))?;
        }
        self.todo("clock check", Some(step), &mut |r| r.clock_issues())
    }

    fn osc_field(&mut self, osc: &str) -> R<Option<El>> {
        match self.all("", |e| e.role == "text" && e.value == osc)?.first() {
            Some(at) => self.near(at, "text", (-150, -50), (-9, 9)),
            None => Ok(None),
        }
    }

    fn set_input(&mut self, osc: &str, val: &str) -> R<Status> {
        let val = re!(r"(?i)\s*[mk]?hz").replace(val, "").into_owned();
        self.tab("Clock Configuration")?;
        let Some(field) = self.osc_field(osc)? else { return fail(format!("{osc} has no input frequency; switch its crystal on in RCC first.")) };
        if same_value(&field.value, &val) {
            return Ok(SAME);
        }
        if !field.is("enabled") {
            return fail(format!("The {osc} input frequency is greyed out; switch its crystal on in RCC first."));
        }
        self.type_into(&field, &val)?;
        self.guard_value()?;
        if !self.until(1.5, |r| Ok(r.osc_field(osc)?.is_some_and(|f| same_value(&f.value, &val))))? {
            return fail(format!("The {osc} input frequency did not become {val}."));
        }
        Ok(DONE)
    }

    fn mux_radio(&mut self, head: &El, source: &str) -> R<Option<El>> {
        let top = head.rect;
        // stop before the next mux in the same column so a missing input never matches a mux below it
        let next_mux = self
            .all("", |e| e.role == "label" && e.name.to_lowercase().ends_with(" mux") && e.rect.y > top.y && (e.rect.x - top.x).abs() < 80)?
            .into_iter()
            .map(|e| e.rect.y)
            .min()
            .unwrap_or(top.y + 190)
            .min(top.y + 190);
        let mut labels = self.all("", |e| {
            e.role == "label" && norm(&e.name) == norm(source) && e.rect.y > top.y && e.rect.y < next_mux && (-50..=95).contains(&(e.rect.x - top.x))
        })?;
        labels.sort_by_key(|e| ((e.rect.x - top.x).abs(), e.rect.y));
        match labels.first() {
            // every mux radio sits strictly below its label (2..=30 px; on U5G9 the previous row's radio sits at dy=+1)
            Some(l) => match self.near(l, "radio button", (10, 90), (2, 30))? {
                Some(r) => Ok(Some(r)),
                None => self.near(l, "radio button", (-90, -10), (2, 30)),
            },
            None => Ok(None),
        }
    }

    fn mux(&mut self, names: &[&str]) -> R<Option<El>> {
        Ok(self.all("", |e| e.role == "label" && names.iter().any(|n| e.name.eq_ignore_ascii_case(n)))?.into_iter().next())
    }

    fn set_periph_mux(&mut self, key: &str, source: &str) -> R<Status> {
        self.tab("Clock Configuration")?;
        let labels: Vec<String> = self
            .all("", |e| e.role == "label" && e.name.to_lowercase().ends_with(" mux"))?
            .into_iter()
            .map(|e| e.name)
            .collect();
        if labels.is_empty() {
            return fail("The clock tree is not on screen.");
        }
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let name = match_clock_mux(&refs, key).map_err(Stop::Fail)?;
        self.set_mux(&[&name], source)
    }

    fn set_mux(&mut self, names: &[&str], source: &str) -> R<Status> {
        self.tab("Clock Configuration")?;
        let Some(mut head) = self.wait(1.0, |r| r.mux(names))? else { return fail(format!("There is no {} in this clock tree.", q(names[0]))) };
        let Some(mut at) = self.mux_radio(&head, source)? else { return fail(format!("{} is not an input of {}.", q(source), head.name)) };
        if at.checked_state == "true" {
            return Ok(SAME);
        }
        if !at.is("enabled") {
            return fail(format!("{source} is greyed out in {}; switch its peripheral or oscillator on first.", head.name));
        }
        // peripheral muxes sit further down the clock tree, and in a small window to the right; scroll into view before clicking
        if at.is("hidden") {
            self.show(Act::Show(at.rect))?;
            head = self.mux(names)?.unwrap_or(head);
            at = self.mux_radio(&head, source)?.unwrap_or(at);
        }
        let (top_y, bot_y) = (self.main.rect.y + 180, self.main.rect.bottom() - 40);
        for _ in 0..24 {
            let cy = at.rect.cy();
            if (top_y..=bot_y).contains(&cy) {
                break;
            }
            let dir = if cy > bot_y { 6 } else { -6 };
            self.scroll(self.main.rect.cx(), self.main.rect.cy(), dir)?;
            head = self.mux(names)?.unwrap_or(head);
            let Some(moved) = self.mux_radio(&head, source)? else { break };
            if moved.rect.cy() == cy {
                break;
            }
            at = moved;
        }
        self.click(&at)?;
        self.guard(NO_SOLVER)?;
        if !self.until(1.5, |r| {
            let h = r.mux(names)?.unwrap_or_else(|| head.clone());
            Ok(r.mux_radio(&h, source)?.is_some_and(|e| e.checked_state == "true"))
        })? {
            return fail(format!("{} did not switch to {source}.", head.name));
        }
        Ok(DONE)
    }

    fn ahb(&mut self) -> R<El> {
        match self.all("", |e| e.role == "label" && ["AHB Prescaler", "HPRE Prescaler"].contains(&e.name.as_str()))?.into_iter().next() {
            Some(e) => Ok(e),
            None => fail("The AHB prescaler is not on screen."),
        }
    }

    fn set_ahb(&mut self, val: &str) -> R<Status> {
        self.tab("Clock Configuration")?;
        let combo = |r: &mut Self| -> R<Option<El>> {
            let head = r.ahb()?;
            r.near(&head, "combo box", (-20, 20), (8, 45))
        };
        let Some(at) = combo(self)? else { return fail("The AHB prescaler is not on screen.") };
        if same_value(&at.value, val) {
            return Ok(SAME);
        }
        self.pick_of(&at, val)?;
        self.guard(NO_SOLVER)?;
        if !self.until(1.5, |r| Ok(combo(r)?.is_some_and(|e| same_value(&e.value, val))))? {
            return fail(format!("The AHB prescaler did not become {val}."));
        }
        Ok(DONE)
    }

    /// The box under 'HCLK (MHz)'. H7 trees have no such label; there it follows the HPRE prescaler.
    fn hclk_field(&mut self) -> R<Option<El>> {
        match self.label("HCLK (MHz)")? {
            Some(l) => self.near(&l, "text", (-20, 20), (8, 45)),
            None => {
                let head = self.ahb()?;
                self.near(&head, "text", (60, 130), (8, 45))
            }
        }
    }

    fn set_hclk(&mut self, val: &str, free: bool) -> R<Status> {
        self.tab("Clock Configuration")?;
        let Some(at) = self.hclk_field()? else { return fail("The HCLK field is not on screen.") };
        let goal: f64 = val.parse().map_err(|_| format!("{} is not a frequency.", q(val)))?;
        self.wake_clock()?;
        let had_real = self.real_hclk()?.is_some();
        if same_value(&at.value, val) && self.real_hclk()?.is_none_or(|r| (r - goal).abs() < 0.01) {
            return Ok(SAME);
        }
        for _ in 0..3 {
            // a lost digit would start a search for another frequency
            self.click(&at)?;
            self.overwrite(val)?;
            self.settle(0.03)?;
            if self.until(0.4, |r| Ok(r.hclk_field()?.is_some_and(|f| same_value(&f.value, val))))? {
                break;
            }
        }
        self.keys("enter")?;
        self.settle(0.15)?;
        // The search has a window of its own that may open late, and its answer comes in another one. After a failed
        // search the box keeps the typed number although nothing changed: check it upstream.
        let mut refused = false;
        self.until(12.0, |r| {
            refused |= r.look("", false)?.elements.iter().any(|e| re!(r"(?i)no solution found|searched for is out of range").is_match(&e.name) || re!(r"(?i)no solution found|searched for is out of range").is_match(&e.value));
            r.guard(&[("no solution found using the current selected sources", "Cancel"), ("frequency searched for is out of range", "OK")])?;
            if refused {
                return Ok(true);
            }
            if !r.dialogs()?.is_empty() {
                return Ok(false); // a progress dialog hides SYSCLK while the solver runs
            }
            Ok(r.real_hclk()?.map_or(!had_real, |now| (now - goal).abs() < 0.01))
        })?;
        // a page that does not show the real clock: the saved file tells it
        if self.real_hclk()?.map_or(!had_real && !refused, |now| (now - goal).abs() < 0.01) {
            return Ok(DONE);
        }
        if self.mend_units()? {
            return self.set_hclk(val, free);
        }
        let Some(real) = self.real_hclk()? else { return fail(format!("CubeMX found no way to HCLK={val} with these sources.")) };
        let at = self.hclk_field()?.unwrap_or(at);
        self.click(&at)?;
        self.overwrite(&real.to_string())?;
        self.keys("enter")?;
        self.settle(0.1)?;
        self.guard(&[("no solution found", "Cancel")])?;
        if free && self.set_mux(&["System Clock Mux"], "PLLCLK")? == DONE {
            return self.set_hclk(val, false);
        }
        fail(format!("CubeMX found no way to HCLK={val} with these sources; it is still {real} MHz. Try another PLL source or input frequency."))
    }

    /// PLL1 divider lists of the big trees (H7, H5, U5): M, N and the first output share a row, the other
    /// outputs hang below the first.
    fn pll1(&mut self) -> R<Vec<(char, El)>> {
        let labels = self.els(&["label"])?;
        let Some(head) = labels.iter().find(|e| e.name == "DIVM1" || e.name == "PLLM").cloned() else { return Ok(vec![]) };
        if !labels.iter().any(|e| e.name == "DIVM1" || e.name == "PLL1 Source Mux") {
            return Ok(vec![]);
        }
        let Some(m) = self.near(&head, "combo box", (-20, 20), (10, 28))? else { return Ok(vec![]) };
        let combos = self.els(&["combo box"])?;
        let mut row: Vec<El> = combos.iter().filter(|e| (e.rect.y - m.rect.y).abs() < 4 && (0..180).contains(&(e.rect.x - m.rect.x))).cloned().collect();
        row.sort_by_key(|e| e.rect.x);
        if row.len() < 3 {
            return Ok(vec![]);
        }
        let mut outs: Vec<El> = combos.iter().filter(|e| (e.rect.x - row[2].rect.x).abs() < 4 && (0..100).contains(&(e.rect.y - row[2].rect.y))).cloned().collect();
        outs.sort_by_key(|e| e.rect.y);
        let letters = if head.name == "PLLM" { "RQP" } else { "PQR" };
        Ok("MN".chars().zip(row).chain(letters.chars().zip(outs)).collect())
    }

    /// The frequency that goes into PLL1, and its name.
    fn pll_input(&mut self) -> R<(String, f64)> {
        let Some(mux) = self.mux(&["PLL Source Mux", "PLL1 Source Mux"])? else { return fail("The PLL source is not on screen.") };
        let mut src = String::new();
        for n in ["HSE", "HSI", "CSI", "MSIS", "MSI"] {
            if self.mux_radio(&mux, n)?.is_some_and(|r| r.checked_state == "true") {
                src = n.into();
                break;
            }
        }
        let mut rate = self.osc_field(&src)?;
        if rate.is_none()
            && let Some(rc) = self.label(&format!("{src} RC"))?
        {
            rate = self.near(&rc, "text", (-20, 20), (10, 40))?;
        }
        if let Some(v) = rate.and_then(|r| r.value.parse().ok()) {
            return Ok((src, v));
        }
        for l in self.all("", |e| e.role == "label" && e.name == "MSIS")? {
            if src == "MSIS"
                && let Some(khz) = self.near(&l, "combo box", (-20, 20), (10, 30))?.and_then(|c| c.value.parse::<f64>().ok())
            {
                return Ok((src, khz / 1000.0));
            }
        }
        fail(format!("The frequency of the PLL source {} was not found.", first(&[&src, "(none chosen)"])))
    }

    fn set_pll(&mut self, sysclk: f64) -> R<Status> {
        self.tab("Clock Configuration")?;
        let (src, rate) = self.pll_input()?;
        let family = self.part();
        let out = if family.starts_with("STM32U5") { 'R' } else { 'P' };
        let now: Vec<(char, u32)> = self.pll1()?.into_iter().filter_map(|(l, e)| Some((l, number(&e.value)? as u32))).collect();
        let Some(mut choice) = pll_dividers(rate, sysclk, &family, out, &now) else { return fail(format!("No PLL1 dividers give {sysclk} MHz from {src} {rate} MHz.")) };
        choice.sort_by_key(|(l, _)| *l == out); // the output that feeds the system last
        let mut changed = false;
        for (letter, to) in choice {
            let Some((_, at)) = self.pll1()?.into_iter().find(|(l, _)| *l == letter) else { return fail(format!("PLL1 divider {letter} is not on screen.")) };
            if !at.is("enabled") || same_value(at.value.trim_matches(['/', 'X', 'x', ' ']), &to.to_string()) {
                continue;
            }
            let as_shown: String = at.value.chars().take(2).chain(to.to_string().chars()).collect();
            self.pick(&at, &as_shown, false)?;
            self.guard(NO_SOLVER)?;
            changed = true;
        }
        Ok(if changed { DONE } else { SAME })
    }

    fn check_hclk(&mut self, val: &str) -> R<Status> {
        let goal: f64 = val.parse().map_err(|_| format!("{} is not a frequency.", q(val)))?;
        let right = |r: &mut Self| -> R<bool> { Ok(r.real_hclk()?.is_some_and(|now| (now - goal).abs() < 0.01)) };
        if !self.until(1.5, right)? {
            if self.wake_clock()? && self.until(1.5, right)? {
                return Ok(DONE);
            }
            let now = self.real_hclk()?;
            return fail(format!("HCLK is {} instead of {val}.", now.map_or("unknown".into(), |n| n.to_string())));
        }
        Ok(SAME)
    }

    /// Seen on a U575: the right source is chosen, and CubeMX still has 0 MHz behind it (and saves another frequency).
    /// To choose a different source and then this one again makes it count.
    fn wake_clock(&mut self) -> R<bool> {
        if self.real_hclk()? != Some(0.0) || !self.count_again()? {
            return Ok(false);
        }
        let id = self.s.id();
        self.s.run.failed.push(Entry { id, step: "system clock".into(), why: "CubeMX showed 0 MHz behind the right source".into(), solved: "another source chosen and this one again".into() });
        Ok(true)
    }

    fn count_again(&mut self) -> R<bool> {
        let names = ["System Clock Mux"];
        let Some(head) = self.mux(&names)? else { return Ok(false) };
        let (mut on, mut other) = (None, None);
        for source in ["HSI", "PLLCLK", "HSE", "MSIS", "MSI", "CSI"] {
            match self.mux_radio(&head, source)? {
                Some(e) if e.checked_state == "true" => on = Some(source),
                Some(e) if e.is("enabled") => other = other.or(Some(source)),
                _ => {}
            }
        }
        let (Some(on), Some(other)) = (on, other) else { return Ok(false) };
        self.set_mux(&names, other)?;
        self.set_mux(&names, on)?;
        Ok(true)
    }

    /// Under its name, or above it on U5.
    fn sysclk_box(&mut self) -> R<Option<El>> {
        let Some(l) = self.label("SYSCLK (MHz)")? else { return Ok(None) };
        Ok(match self.near(&l, "text", (-20, 20), (8, 45))? {
            Some(e) => Some(e),
            None => self.near(&l, "text", (-20, 20), (-45, -8))?,
        })
    }

    /// HCLK computed from SYSCLK and the prescalers on screen.
    fn real_hclk(&mut self) -> R<Option<f64>> {
        let Some(mut value) = self.sysclk_box()?.and_then(|b| b.value.parse::<f64>().ok()) else { return Ok(None) };
        for name in ["D1CPRE Prescaler", "AHB Prescaler", "HPRE Prescaler"] {
            for at in self.all("", |e| e.role == "label" && e.name == name)? {
                if let Some(by) = self.near(&at, "combo box", (-20, 20), (8, 45))?.and_then(|c| number(&c.value)) {
                    value /= by;
                }
            }
        }
        Ok(Some(value))
    }

    /// Dividers set by hand leave the APB buses at HCLK, on H7 far above their limit.
    fn fix_apb(&mut self) -> R<Status> {
        let mut done = SAME;
        for l in self.all("", |e| e.role == "label" && re!(r"^[\d.]+ MHz max$").is_match(&e.name))? {
            let (combo, hclk) = (self.near(&l, "combo box", (-100, -40), (-16, 16))?, self.real_hclk()?);
            let (Some(combo), Some(hclk), Some(limit)) = (combo.filter(|c| c.is("enabled")), hclk, number(&l.name)) else { continue };
            let by = |i: &str| number(i).unwrap_or(1.0);
            let fits = combo.items.iter().filter(|i| hclk / by(i) <= limit).min_by(|a, b| by(a).total_cmp(&by(b))).cloned();
            if let Some(to) = fits
                && hclk / by(&combo.value) > limit
            {
                self.pick(&combo, &to, false)?;
                self.guard(NO_SOLVER)?;
                done = DONE;
            }
        }
        Ok(done)
    }

    /// CubeMX saves a tree with red boxes without a word; say so.
    fn clock_issues(&mut self) -> R<Status> {
        self.tab("Clock Configuration")?;
        // the button goes grey a moment after the last value, and it is not to be seen behind the question about it
        let clean = |r: &mut Self| -> R<bool> {
            r.guard(NO_SOLVER)?;
            let solve = r.named("push button", "Resolve Clock Issues")?;
            Ok(!solve.iter().any(|b| b.is("enabled")) && (!solve.is_empty() || r.label("System Clock Mux")?.is_some()))
        };
        if self.until(1.5, clean)? {
            return Ok(SAME);
        }
        if self.mend_units()? && self.until(1.5, clean)? {
            return Ok(DONE);
        }
        // the mark can stay from a value that is right by now, until the page opens again
        self.tab("Pinout & Configuration")?;
        self.tab("Clock Configuration")?;
        if self.until(3.0, clean)? {
            return Ok(SAME);
        }
        if self.named("push button", "Resolve Clock Issues")?.is_empty() {
            return fail("The clock tree is not on screen, so its values could not be checked.");
        }
        fail("The clock tree still has a value out of range (red box; 'Resolve Clock Issues' is active).")
    }

    /// Now and then CubeMX 6.18 loses the unit of the input frequencies by itself when the clock page opens: 8 MHz
    /// becomes 8 Hz and 32.768 kHz becomes 0.03277 (seen on an F429 and a U575). True when something was repaired.
    fn mend_units(&mut self) -> R<bool> {
        let mut mended = false;
        // ponytail: a frequency with more than three digits is shown rounded, so it is left to the plan's hse=
        if let Some(at) = self.osc_field("HSE")?.filter(|e| e.is("enabled") && re!(r"^0?\.0000\d*$").is_match(e.value.trim())) {
            let hz = format!("{:.6}", at.value.trim().parse::<f64>().unwrap_or(0.0) * 1e6);
            let hz = hz.trim_end_matches('0').trim_end_matches('.');
            if hz.replace('.', "").trim_start_matches('0').len() <= 3 {
                self.type_into(&at, hz)?;
                self.guard(NO_SOLVER)?;
                // the callers try again after a repair, so it must be one
                mended = self.until(1.0, |r| Ok(r.osc_field("HSE")?.is_some_and(|e| same_value(&e.value, hz))))?;
            }
        }
        mended |= self.mend_lse()?;
        if mended {
            let after = self.receipts.last().map_or("opening the page".into(), |r| r.step.clone());
            let id = self.s.id();
            self.s.run.failed.push(Entry { id, step: "clock input frequencies".into(), why: format!("CubeMX lost their unit after: {after}"), solved: "typed again".into() });
        }
        Ok(mended)
    }

    /// The box is locked for a crystal, and 'reset clock' makes it worse; in bypass mode it takes the right value.
    fn mend_lse(&mut self) -> R<bool> {
        if !self.osc_field("LSE")?.is_some_and(|e| re!(r"^0?\.0\d*$").is_match(e.value.trim())) {
            return Ok(false);
        }
        let key = "Low Speed Clock (LSE)";
        self.open_page("RCC")?;
        let was = self.mode_control(key, "", true)?.map_or(String::new(), |e| e.value);
        if was.is_empty() || norm(&was) == "disable" {
            self.tab("Clock Configuration")?;
            return Ok(false);
        }
        self.one_setting(key, "BYPASS Clock Source")?;
        let clock_page = |r: &mut Self| -> R<Option<El>> {
            r.tab("Clock Configuration")?;
            r.guard(NO_SOLVER)?;
            r.wait(3.0, |r| r.osc_field("LSE"))
        };
        if let Some(at) = clock_page(self)? {
            self.type_into(&at, "32.768")?;
        }
        self.open_page("RCC")?;
        self.one_setting(key, &was)?;
        Ok(clock_page(self)?.is_some_and(|e| same_value(&e.value, "32.768")))
    }

    // ---- errors that CubeMX only paints ----------------------------------------------------------------------------

    /// A value out of range is saved without a word; only a pink cross on the tab tells.
    fn check_errors(&mut self) -> R<Status> {
        self.back_to_project()?;
        self.guard(NO_SOLVER)?;
        self.refresh()?;
        let at = self.main.rect;
        let tabs = self.all("", |e| e.role == "page tab" && TOPS.contains(&e.name.as_str()))?;
        if !tabs.iter().any(|t| t.name == TOPS[2]) {
            return fail("The tabs of the project are not on screen, so its values could not be checked.");
        }
        let l = tabs.iter().map(|e| e.rect.x).min().unwrap_or(at.x).saturating_sub(at.x).max(0);
        let t = tabs.iter().map(|e| e.rect.y).min().unwrap_or(at.y).saturating_sub(at.y).max(0);
        let r = tabs.iter().map(|e| e.rect.right()).max().unwrap_or(at.right()).saturating_sub(at.x);
        let b = tabs.iter().map(|e| e.rect.bottom()).max().unwrap_or(at.bottom()).saturating_sub(at.y);
        let img = self.picture_in(Some(Rect { x: l, y: t, width: r - l, height: b - t }))?;
        let wrong: Vec<String> = tabs.iter().filter(|t| pink(&img, at, [t.rect.x + 20, t.rect.y + 2, t.rect.cx(), t.rect.bottom() - 2])).map(|t| t.name.clone()).collect();
        if wrong.is_empty() {
            return Ok("ok");
        }
        if wrong.iter().any(|w| w == TOPS[1]) {
            self.tab(TOPS[1])?;
            self.guard(NO_SOLVER)?;
            if self.mend_units()? {
                return self.check_errors();
            }
        }
        if wrong[0] != TOPS[0] {
            return fail(format!("CubeMX marks a value as wrong (pink cross) on the tab {}.", wrong.join(" and ")));
        }
        let mut bad: Vec<String> = vec![];
        let mut pages: Vec<String> = vec![];
        for p in self.s.pages.iter().rev().cloned().chain(["RCC".into()]) {
            // the clock changes values on the RCC page
            if !pages.contains(&p) {
                pages.push(p);
            }
        }
        for ip in pages {
            match self.open_page(&ip) {
                Err(Stop::Fail(_)) => continue,
                other => other?,
            }
            self.settle(0.15)?;
            for down in 0..4 {
                let img = self.picture()?;
                let page = self.page()?;
                let rows = self.all("", |e| e.role == "table cell" && e.col_header == "A" && !e.row_label.is_empty())?;
                let values = self.all("", |e| e.role == "table cell" && e.col_header == "B")?;
                for row in &rows {
                    // a wrong value may be no more than the cross: then there is no cell to read
                    let r = row.rect;
                    if pink(&img, at, [r.right() + 1, r.y + 2, r.right() + r.width - 4, r.bottom() - 2]) {
                        let value = values.iter().find(|v| v.row_label == row.row_label).map_or("", |v| first(&[&v.value, &v.name]));
                        let said = format!("{page}: {} = {}", row.row_label, first(&[value, "(empty)"]));
                        if !bad.contains(&said) {
                            bad.push(said);
                        }
                    }
                }
                let tab = self.named("page tab", "Parameter Settings")?.into_iter().next().map(|t| t.rect);
                let marked = tab.is_some_and(|t| pink(&img, at, [t.x + 2, t.y + 2, t.right(), t.bottom() - 2]));
                if rows.is_empty() || down == 3 || !marked {
                    break;
                }
                self.scroll(rows[0].rect.cx(), rows[0].rect.cy(), 4)?;
                self.settle(0.15)?;
            }
        }
        let what = if bad.is_empty() { "look for the pink cross in the peripheral list".into() } else { bad.join("; ") };
        fail(format!("CubeMX marks a value as wrong (pink cross): {what}."))
    }

    // ---- project ---------------------------------------------------------------------------------------------------

    fn op_new(&mut self, step: &Step) -> R {
        let part = step.target.to_uppercase();
        self.todo(&format!("new {}", step.target), None, &mut |r| r.new_project(&part, step))
    }

    /// What the saved file says against the new line of a plan. No later line can change that.
    fn made_otherwise(&self, step: &Step) -> R<Option<String>> {
        let ioc = Ioc::read(Path::new(&self.target))?;
        let all = check::by_chip(Some(&*self.w), &ioc, |irqs, names| check::compare(&ioc, std::slice::from_ref(step), irqs, names));
        Ok(all.into_iter().find_map(|(_, v)| if let Verdict::Differs(why) = v { Some(format!("{why} {}. {MADE}: use another file name for the new one.", self.target)) } else { None }))
    }

    fn new_project(&mut self, part: &str, step: &Step) -> R<Status> {
        for key in ["trustzone", "mpu"] {
            step.opt(key).map_or(Ok(""), |v| tick(key, v))?;
        }
        if self.starting == part {
            return self.new_loads(part, step); // the user came in between
        }
        self.widened = false;
        if self.is_chip(part) {
            if self.main.title.to_lowercase().contains("untitled") && !self.s.untitled.is_empty() {
                if self.s.begun.is_none() {
                    // A question interrupted `new` before begin(): only accept a clean, genuinely new Untitled project.
                    if !self.main.title.contains('*') && self.main.title != self.s.untitled && self.trustzone_matches(step)? {
                        self.begin(step);
                        return Ok(DONE);
                    }
                } else {
                    let side = |s: &Step| s.opt("trustzone").map(is_on);
                    let same = step.opt("trustzone").is_none() || self.s.begun.as_ref().is_some_and(|b| side(b) == side(step));
                    if same && (self.target.is_empty() || self.s.begun_for.is_empty() || same_file(&self.s.begun_for, &self.target)) {
                        return Ok(SAME); // the same plan sent again goes on where it stopped
                    }
                }
            }
            if self.s.ours && !self.target.is_empty() && Path::new(&self.target).exists() {
                let open = self.locate()?;
                if same_file(&open, &self.target) {
                    if let Some(why) = self.made_otherwise(step)? {
                        return fail(why);
                    }
                    self.backup()?; // the user may have saved it since
                    return Ok(SAME);
                }
            }
        }
        if !self.dialogs()?.iter().any(|t| t.starts_with("New Project")) {
            self.act(Act::Refresh(false))?;
            self.keys("ctrl+n")?;
        }
        let begun = self.w.now();
        let (end, mut again) = (begun + 40.0, begun + 4.0);
        let title = loop {
            self.seen.clear();
            let titles = self.dialogs()?;
            match titles.last() {
                Some(t) if t.starts_with("New Project") => break t.clone(),
                Some(t) if REFRESH.iter().any(|(r, _)| r == t) => {
                    let answer = REFRESH.iter().find(|(r, _)| r == t).map_or("", |(_, a)| a);
                    if let Some(b) = self.all(t, |e| e.role == "push button" && norm(&e.name) == answer && e.is("enabled"))?.first() {
                        let b = b.clone();
                        self.click(&b)?;
                    }
                }
                Some(t) if !t.is_empty() => self.guard(REFRESH)?, // one of those may have come up since
                None if self.w.now() > again => {
                    self.keys("ctrl+n")?; // nothing at all opened: the key press was lost
                    again += 10.0;
                }
                _ => {}
            }
            if self.w.now() > end {
                return fail(format!("The chip selector did not open; open windows: {}", list(&titles)));
            }
            self.w.sleep(0.05);
        };
        let Some(search) = self.wait(10.0, |r| Ok(r.all(&title, |e| ["combo box", "text"].contains(&e.role.as_str()) && e.name == "PN_search")?.into_iter().next()))? else {
            return fail("The part number box of the chip selector is not on screen.");
        };
        self.act(Act::Refresh(true))?;
        let reel = format!("{part}TR"); // some are sold on a reel only
        let row = |r: &mut Self| -> R<Option<El>> {
            let mut all = r.all(&title, |e| e.role == "table cell" && [part, &reel].iter().any(|p| e.name.eq_ignore_ascii_case(p)) && e.col_header.contains("Commercial"))?;
            all.sort_by_key(|e| e.name.len());
            Ok(all.into_iter().next())
        };
        let mut hit = None;
        for _ in 0..3 {
            // a refresh window that opens late swallows the keys
            if self.dialogs()?.last().is_some_and(|t| REFRESH.iter().any(|(r, _)| r == t)) {
                self.guard(REFRESH)?;
            }
            self.click_at(search.rect.x + 40, search.rect.cy(), 1)?;
            self.overwrite(part)?;
            hit = self.wait(4.0, row)?;
            if hit.is_some() {
                break;
            }
        }
        if hit.is_none() {
            let short: String = part.chars().take(9).collect();
            let mut near: Vec<String> = self.all(&title, |e| ["table cell", "list item"].contains(&e.role.as_str()) && e.name.to_uppercase().starts_with(&short))?.into_iter().map(|e| e.name).collect();
            near.sort();
            near.dedup();
            near.truncate(8);
            return fail(format!("{part} is not in the chip list. Similar: {}", list(&near)));
        }
        if !self.all(&title, |e| e.role == "list item")?.is_empty() {
            self.keys("esc")?;
            self.settle(0.05)?;
        }
        let Some(hit) = self.wait(2.0, row)? else { return fail("The chip went out of the list again.") };
        self.click(&hit)?;
        let start = self.wait(6.0, |r| Ok(r.all(&title, |e| e.role == "push button" && norm(&e.name) == "startproject" && e.is("enabled"))?.into_iter().next()))?;
        let Some(start) = start else { return fail("Start Project stayed greyed out after choosing the chip.") };
        let before = self.look_windows("FindPeripheralComboBox")?;
        let old_title = before.main().map(|m| m.title.clone()).unwrap_or_else(|| self.main.title.clone());
        let old_probe = before.elements.iter().find(|e| e.name == "FindPeripheralComboBox").map(|e| e.value.clone());
        self.click(&start)?;
        // still the title of the old project until this one has loaded
        self.s.untitled = first(&[&old_title, "-"]).into();
        self.starting = part.into();
        self.starting_old = Some((old_title, old_probe));
        self.new_loads(part, step)
    }

    /// Answer what CubeMX asks while the new project loads, until it is there.
    fn new_loads(&mut self, part: &str, step: &Step) -> R<Status> {
        let mpu = if step.opt("mpu").is_some_and(is_on) { "Yes" } else { "No" };
        let asked: Vec<(&str, &str)> = step.opt("mpu").map(|_| ("such default configuration", mpu)).into_iter().collect();
        let (old_title, old_probe) = self.starting_old.clone().unwrap_or_default();
        let mut left = old_probe.is_none();
        let mut stuck_since: Option<f64> = None;
        let end = self.w.now() + 90.0;
        loop {
            self.seen.clear();
            let snap = self.look_windows("FindPeripheralComboBox")?;
            let open = snap.dialogs().last().map(|d| d.title.clone());
            let now_title = snap.main().map(|m| m.title.as_str()).unwrap_or("");
            let probe = snap.elements.iter().find(|e| e.name == "FindPeripheralComboBox");
            if !left {
                let ignore_gone = open.as_deref().is_some_and(|t| t.starts_with("New Project") || t.to_lowercase().contains("warning"));
                let gone = probe.is_none() && !ignore_gone;
                let replaced = match (&old_probe, probe) {
                    (Some(old_id), Some(p)) => !old_id.is_empty() && !p.value.is_empty() && p.value != *old_id,
                    _ => false,
                };
                let title_changed = !old_title.is_empty() && !now_title.is_empty() && now_title != old_title && !now_title.contains('*');
                if gone || replaced || title_changed {
                    left = true;
                }
            }
            match open {
                None if probe.is_some() => {
                    if left {
                        break;
                    }
                    // New Project closed with no dialog open, yet the old project is still on screen.
                    let since = *stuck_since.get_or_insert(self.w.now());
                    if self.w.now() - since > 3.0 {
                        self.starting.clear();
                        self.starting_old = None;
                        self.s.untitled.clear();
                        self.refresh()?;
                        return fail(format!("CubeMX kept the previous project open ({}) instead of creating a new {part} project.", q(&self.main.title)));
                    }
                }
                Some(t) if !t.is_empty() && !t.starts_with("New Project") => {
                    stuck_since = None;
                    if self.trustzone(&t, step.opt("trustzone").unwrap_or(""))? {
                        left = true;
                    } else {
                        if !t.to_lowercase().contains("warning") {
                            left = true;
                        }
                        self.guard(&asked)?;
                    }
                }
                Some(t) if t.is_empty() => {
                    stuck_since = None;
                    left = true; // untitled progress dialog while the new project loads
                }
                _ => {
                    stuck_since = None;
                }
            }
            if self.w.now() > end {
                self.starting.clear();
                self.starting_old = None;
                return fail("The new project did not finish loading.");
            }
            self.w.sleep(0.15);
        }
        self.starting.clear();
        self.starting_old = None;
        self.settle(0.2)?;
        self.refresh()?;
        if !self.is_chip(part) {
            return fail(format!("The open project is {}, not {part}.", q(&self.main.title)));
        }
        if !self.open_name().is_empty() || self.main.title.contains('*') {
            self.s.untitled.clear();
            return fail(format!("The open project is {}, not a new {part} project.", q(&self.main.title)));
        }
        if !self.trustzone_matches(step)? {
            self.s.untitled.clear();
            return fail(format!("The open project has TrustZone on, not off; CubeMX did not create a new {part} project."));
        }
        self.begin(step);
        Ok(DONE)
    }

    /// False when the plan asked for TrustZone off and the open project shows TrustZone radio buttons on screen.
    /// Does not inspect FindPeripheralComboBox items, which CubeMX leaves populated with the previous chip right after `new`.
    fn trustzone_matches(&mut self, step: &Step) -> R<bool> {
        Ok(!(step.opt("trustzone").is_some_and(is_off) && self.trustzone_on()?))
    }

    /// Is the open project for this part number?
    fn is_chip(&self, part: &str) -> bool {
        is_chip(&self.part(), part, |name| self.w.chip(name).is_ok())
    }

    /// A new project of ours is open.
    fn begin(&mut self, step: &Step) {
        self.fresh_project();
        (self.s.untitled, self.s.begun, self.s.ours, self.sure) = ("-".into(), Some(step.clone()), true, false);
        self.s.ioc.clear();
        self.s.begun_for = self.target.clone();
    }

    /// The open project was there before the plan.
    fn not_ours(&mut self) {
        self.fresh_project();
        (self.s.ours, self.s.begun) = (false, None);
    }

    /// Nothing of the last project holds for this one.
    fn fresh_project(&mut self) {
        (self.widened, self.chip, self.chip_box, self.late_pin) = (false, None, None, false);
        self.s.pages.clear();
        self.s.modes_set.clear();
        self.s.seen.clear();
        self.s.failed.clear();
        self.s.learned.clear();
        self.s.choices.clear();
    }

    /// The TrustZone question, when the plan answers it. It can be on screen a moment before its buttons are.
    fn trustzone(&mut self, title: &str, choice: &str) -> R<bool> {
        let els = self.look(title, false)?.elements.clone();
        if choice.is_empty() || !norm(title).contains("trustzone") && !els.iter().any(|e| norm(&e.name).contains("trustzone")) {
            return Ok(false);
        }
        let on = is_on(choice);
        let want = if on { "with trustzone" } else { "without trustzone" };
        let radio = els.iter().find(|e| e.role == "radio button" && e.name.to_lowercase().starts_with(want)).cloned();
        let press = if radio.is_some() { "ok" } else if on { "yes" } else { "no" };
        let button = els.iter().find(|e| e.role == "push button" && norm(&e.name) == press).cloned();
        for e in [&radio, &button].into_iter().flatten() {
            self.click(e)?;
        }
        Ok(true)
    }

    fn op_open(&mut self, step: &Step) -> R {
        let path = full(&step.target);
        self.todo(&format!("open {}", step.target), None, &mut |r| {
            let was = r.s.ioc.clone();
            let made_by_us = r.s.ours && same_file(&was, &path);
            if same_file(&r.locate()?, &path) {
                if !same_file(&was, &path) {
                    r.not_ours();
                }
                return Ok(SAME);
            }
            r.load(&path)?;
            r.not_ours();
            r.s.ours = made_by_us;
            Ok(DONE)
        })?;
        self.backup()
    }

    fn op_reopen(&mut self, step: &Step) -> R {
        self.todo("open the saved project again", None, &mut |r| r.load(&step.target).map(|_| DONE))
    }

    /// Open an .ioc file in the CubeMX that is running.
    fn load(&mut self, path: &str) -> R {
        self.opening = true;
        let done = self.load_file(path);
        self.opening = false;
        done
    }

    fn load_file(&mut self, path: &str) -> R {
        if !Path::new(path).is_file() {
            return fail(format!("File not found: {path}"));
        }
        self.refresh()?;
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let again = self.open_name() == name;
        let chooser = |r: &mut Self| -> R<bool> { Ok(r.dialogs()?.last().is_some_and(|t| t == CHOOSER)) };
        if !chooser(self)? {
            self.guard(&[])?;
            self.keys("ctrl+l")?;
            // it may ask first whether the open project shall be saved
            let there = self.until(8.0, |r| {
                r.guard(&[])?;
                chooser(r)
            })?;
            if !there {
                return fail("The window to open a project is not on screen.");
            }
        }
        let (_, els) = self.read_dialog(CHOOSER)?;
        let Some(field) = els.iter().filter(|e| e.role == "text").max_by_key(|e| e.rect.y) else { return fail("The window to open a project has no field for the name.") };
        self.sure = false;
        self.type_into(field, path)?;
        if again {
            // the same file once more: do not take the old picture for the new one
            self.until(2.0, |r| {
                let s = r.look_windows("FindPeripheralComboBox")?;
                Ok(!s.dialogs().is_empty() || !s.elements.iter().any(|e| e.name == "FindPeripheralComboBox"))
            })?;
        }
        let end = self.w.now() + 90.0;
        loop {
            self.seen.clear();
            let snap = self.look_windows("FindPeripheralComboBox")?;
            let there = snap.main().is_some_and(|m| m.title.contains(&name));
            match snap.dialogs().last() {
                None if there && snap.elements.iter().any(|e| e.name == "FindPeripheralComboBox") => break,
                Some(d) if !d.title.is_empty() && d.title != CHOOSER => self.guard_for(&[], 90.0, false)?,
                _ => {}
            }
            if self.w.now() > end {
                return fail(format!("{name} did not finish loading."));
            }
            self.w.sleep(0.15);
        }
        self.settle(0.3)?;
        (self.s.ioc, self.s.begun, self.widened, self.sure) = (path.into(), None, false, true);
        self.s.untitled.clear();
        self.refresh()
    }

    /// The state of a file: what we have written, or copied, needs no copy.
    fn state(path: &str) -> (String, u64) {
        let time = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        (path.into(), time.map_or(0, |t| t.as_micros() as u64))
    }

    fn is_safe(&mut self, path: &str) {
        self.s.safe.retain(|(p, _)| p != path);
        self.s.safe.push(Self::state(path));
    }

    /// A copy of a file that we have not written, before the first change. No copy, no change.
    fn backup(&mut self) -> R {
        let path = self.project_path("");
        if path.is_empty() || !Path::new(&path).is_file() || self.s.safe.contains(&Self::state(&path)) {
            return Ok(());
        }
        let stamp: String = learn::now_utc().chars().filter(char::is_ascii_digit).collect();
        let names = (1..).map(|n| format!("{path}.stm32mx_backup_{stamp}{}", if n == 1 { String::new() } else { format!("_{n}") }));
        let free = names.into_iter().find(|p| !Path::new(p).exists()).unwrap_or_default();
        if let Err(e) = std::fs::copy(&path, free) {
            return fail(format!("{path} could not be copied before the first change ({e}), so nothing was changed."));
        }
        self.is_safe(&path);
        Ok(())
    }

    /// Before the first change: may the plan save where it wants to?
    fn check_target(&mut self, steps: &[Step]) -> R {
        let target = self.target.clone();
        if !steps.iter().any(|s| s.kind == "save") {
            return Ok(());
        }
        let first = steps.first().cloned().unwrap_or_default();
        if first.kind == "new" {
            if Path::new(&target).exists() {
                let open = if self.s.ours && self.is_chip(&first.target.to_uppercase()) { self.locate()? } else { String::new() };
                let goes_on = self.s.ours && same_file(&open, &target) && self.is_chip(&first.target.to_uppercase());
                if !goes_on {
                    return fail(format!("{target} already exists, so nothing was changed. To work on that project start the plan with 'open {target}' instead of the new line. For a new project choose another name."));
                }
            }
        } else {
            let open = if ["open", "reopen"].contains(&first.kind.as_str()) { full(&first.target) } else { self.locate()? };
            if !open.is_empty() && !same_file(&open, &target) {
                return fail(format!("Nothing was changed, because the project {open} cannot be saved as {target}: CubeMX saves a project in its own file only. Use its own path, or make a new project."));
            }
        }
        Ok(())
    }

    /// All lines are done again. Only a project of the wrong kind stays one.
    fn forget_failed(&mut self) {
        self.receipts.retain(|r| r.status != BAD || r.message.contains(MADE));
    }

    /// What failed and did not work later on.
    fn still_bad(&self) -> Vec<Receipt> {
        let same = |r: &Receipt, b: &Receipt| ![BAD, "differs"].contains(&r.status) && r.step.strip_prefix(&b.step).is_some_and(|x| x.is_empty() || x.starts_with(" ("));
        self.receipts.iter().enumerate().filter(|(i, b)| b.status == BAD && !self.receipts[i + 1..].iter().any(|r| same(r, b))).map(|(_, r)| r.clone()).collect()
    }

    fn op_save(&mut self, step: &Step) -> R {
        let target = full(&step.target);
        let name = format!("save {}", step.target);
        let begun = self.s.begun.clone();
        self.todo(&name, None, &mut |r| r.save_as(&target))?;
        if self.receipts.last().is_none_or(|r| r.status != DONE) {
            return Ok(());
        }
        self.saved = true;
        // already reported: a setting by its number, because the plan may name its group by now
        let ids: BTreeSet<u64> = self.s.failed.iter().filter(|f| !f.old).flat_map(|f| (f.redo.id..).take(f.redo.opts.len())).collect();
        let failed: Vec<String> = self.receipts.iter().filter(|r| r.status == BAD).map(|r| r.step.to_lowercase()).collect();
        let known = |s: &Step| if s.kind == "set" { ids.contains(&s.id) } else { failed.iter().any(|f| f.strip_prefix(&check::about(s).to_lowercase()).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'))) };
        let (mut all, mut seen) = (check::each(&self.s.all), check::each(&self.s.seen));
        for s in all.iter_mut().chain(&mut seen).filter(|s| s.kind == "set") {
            if self.had_it(&s.target, s.id, &s.opts[0].0)? {
                s.kind.clear();
            }
        }
        let single = |steps: &[Step]| -> R<Vec<Step>> { Ok(check::by_chip(Some(&*self.w), &Ioc::read(Path::new(&target))?, |_, names| check::single(steps, names))) };
        let refused = |s: &Step, why: &str| s.kind == "set" && self.s.judged.get(&s.id).is_some_and(|w| !w.is_empty() && w.contains(why));
        // also what an earlier command did of this plan. What was not done hides no line before it
        let latest = single(&all.into_iter().filter(|s| !known(s) && !refused(s, "")).collect::<Vec<_>>())?;
        let mut earlier = single(&seen.into_iter().filter(|s| !refused(s, UNCLEAR)).collect::<Vec<_>>())?;
        earlier.retain(|s| !latest.iter().any(|l| l.kind == s.kind && norm(&check::about(l)) == norm(&check::about(s))));
        let judge = |r: &Self, among: &[Step]| -> R<Vec<(Step, Verdict)>> {
            let ioc = Ioc::read(Path::new(&target))?;
            Ok(check::by_chip(Some(&*r.w), &ioc, |irqs, names| check::compare(&ioc, among, irqs, names)))
        };
        let differs = |(s, v)| if let Verdict::Differs(why) = v { Some((s, why)) } else { None };
        let wrong = |r: &Self, among: &[Step]| -> R<Vec<(Step, String)>> { Ok(judge(r, among)?.into_iter().filter_map(differs).collect()) };
        let (open, rest): (Vec<_>, Vec<_>) = if self.blind() { (vec![], vec![]) } else { judge(self, &latest)?.into_iter().partition(|(_, v)| *v == Verdict::Open) };
        let missing: Vec<(Step, String)> = rest.into_iter().filter_map(differs).collect();
        let reset = self.read_again(open.into_iter().map(|(s, _)| s))?;
        if reset || !missing.is_empty() {
            // a click can be lost although the screen shows it; the file has the last word
            for (s, _) in &missing {
                if s.kind == "irq" {
                    // the box is ticked on screen, so tick it afresh
                    let context = s.opts.iter().filter(|(k, _)| norm(k) == "context").cloned().collect();
                    self.op_irq(&Step { target: format!("{}=off", s.name()), opts: context, ..s.clone() })?;
                }
                if let Err(stop) = self.op(s) {
                    let Stop::Fail(message) = stop else { return Err(stop) };
                    self.receipts.push(Receipt { step: s.line.clone(), status: BAD, message }); // the save itself is done
                }
            }
            let good: Vec<String> = self.receipts.iter().filter(|r| r.status != BAD).map(|r| r.step.clone()).collect();
            self.receipts.retain(|r| r.status != BAD || !good.contains(&r.step) || r.message.contains(UNCLEAR));
            self.s.failed.retain(|f| !good.contains(&f.step));
            self.todo(&format!("{name} (again)"), None, &mut |r| r.save_as(&target))?;
            for (s, why) in wrong(self, &latest)? {
                self.receipts.push(Receipt { step: s.line, status: BAD, message: format!("{why}, although the screen shows it. Send the line and the save line again.") });
            }
        }
        self.mend_old_clock(&target, &name)?;
        if let Some(new) = begun
            && let Some(message) = self.made_otherwise(&new)?
        {
            self.receipts.push(Receipt { step: new.line, status: BAD, message });
        }
        // byte for byte, whatever its letters are written in
        let raw: String = std::fs::read(&target).unwrap_or_default().into_iter().map(char::from).collect();
        if let Some(good) = without_spoiled_clock(&raw).filter(|_| !self.s.reopened) {
            std::fs::write(&target, good.chars().map(|c| c as u8).collect::<Vec<_>>()).map_err(|e| format!("{target}: {e}"))?;
            self.is_safe(&target);
            let id = self.s.id();
            self.s.run.failed.push(Entry { id, step: "saved clock".into(), why: "CubeMX wrote names instead of values into the clock part of the file".into(), solved: "lines taken out and the project opened again".into() });
            self.spoiled = true;
        }
        if !self.stuck() {
            self.finish_run(&Ioc::read(Path::new(&target))?);
        }
        for (s, why) in wrong(self, &earlier)? {
            // may have been changed on purpose since: say it, never undo it
            self.receipts.push(Receipt { step: format!("{} ({why})", s.line), status: "differs", message: String::new() });
        }
        Ok(())
    }

    /// The file leaves a default out, and a later line can bring one back: a new transfer mode of the DMA2D resets the
    /// colours. So what the file does not tell is read on the screen, now that all is set. True when one had to be set anew.
    fn read_again(&mut self, open: impl Iterator<Item = Step>) -> R<bool> {
        let mut reset = false;
        for s in open.filter(|s| s.kind == "set") {
            let Some((key, val)) = s.opts.first() else { continue };
            if self.names_of(&s.target)?.is_none() {
                continue; // without ST's files that would be the whole plan again
            }
            self.sign(&s.line, 15);
            self.at = s.id;
            match self.open_page(&s.target).and_then(|_| self.one_setting(key, val)) {
                Ok(DONE) => {
                    reset = true;
                    for r in self.receipts.iter_mut().filter(|r| r.step == s.line) {
                        (r.status, r.step) = (DONE, format!("{} (again, a later line had reset it)", r.step));
                    }
                }
                Ok(_) | Err(Stop::Fail(_)) => {} // it stays under not_verified
                Err(stop) => return Err(stop),
            }
        }
        Ok(reset)
    }

    /// The clocks in the saved file must fit each other: CubeMX works out rates and timings with them.
    fn mend_old_clock(&mut self, target: &str, name: &str) -> R {
        let old = || -> R<Option<String>> { Ok(check::old_clock(&Ioc::read(Path::new(target))?)) };
        let Some(why) = old()? else { return Ok(()) };
        let mut solved = String::new();
        if self.s.all.iter().any(|s| s.kind == "clock") && !self.blind() {
            self.todo("clock counted again", None, &mut |r| {
                r.tab("Clock Configuration")?;
                r.guard(NO_SOLVER)?;
                Ok(if r.count_again()? { DONE } else { SAME })
            })?;
            self.receipts.retain(|r| r.step != "clock counted again");
            self.todo(&format!("{name} (again)"), None, &mut |r| r.save_as(target))?;
            if old()?.is_none() {
                solved = "another source chosen and this one again".into();
            } else if !self.s.reopened {
                self.spoiled = true;
                solved = "the project opened again".into();
            }
        }
        if solved.is_empty() {
            self.doubts.push(format!("{why}. CubeMX may have worked out rates and timings with it: open the project again and save it."));
        }
        let id = self.s.id();
        self.s.run.failed.push(Entry { id, step: "saved clock".into(), why, solved });
        Ok(())
    }

    /// CubeMX has lost its own pages: they stay empty, and none opens.
    fn blind(&self) -> bool {
        self.receipts.iter().any(|r| r.status == BAD && r.message.contains(NO_PAGE))
    }

    /// Saved, but something still fails that points to CubeMX and not to the plan. In a long session with large
    /// projects it can stop updating its own pages; opening the saved file again is the cure, once per plan.
    fn stuck(&self) -> bool {
        if self.s.reopened || self.target.is_empty() || !self.receipts.iter().rfind(|r| r.step.starts_with("save ")).is_some_and(|r| r.status == DONE) {
            return false;
        }
        // a cross that comes from a line that CubeMX did not take goes when that line is corrected, not when it opens again
        let bad: Vec<&Receipt> = self.receipts.iter().filter(|r| r.status == BAD).collect();
        let plain = |clock: bool| bad.iter().any(|r| !lost_track(&r.message) && (!clock || r.step.starts_with("clock")));
        let told = |r: &Receipt| r.message.contains("pink cross") && plain(r.message.contains(TOPS[1]));
        self.spoiled || self.s.failed.iter().filter(|f| !f.old).any(|f| lost_track(&f.why)) || bad.iter().any(|r| lost_track(&r.message) && !told(r))
    }

    fn save_as(&mut self, target: &str) -> R<Status> {
        let path = Path::new(target);
        let folder = path.parent().unwrap_or(Path::new(""));
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ioc")) || folder.file_name() != path.file_stem() {
            return fail("CubeMX always saves as <Name>/<Name>.ioc: give a path like C:/work/demo/demo.ioc.");
        }
        // all of this before the first key: CubeMX writes at once
        let open = self.locate()?;
        let has_file = !self.open_name().is_empty();
        if has_file && !same_file(&open, target) {
            let open = first(&[&open, &self.main.title]).to_string();
            return fail(format!("The open project already has its own file ({open}). Nothing was saved, because {target} would be another one: use its own path, or make a new project."));
        }
        let stamp = || std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let before = stamp();
        if !has_file && before.is_some() {
            return fail(format!("{target} already exists and is another project; choose a new name."));
        }
        if has_file {
            self.back_to_project()?;
        } else {
            self.tab("Pinout & Configuration")?;
        }
        self.keys("ctrl+s")?;
        if has_file {
            self.until(0.4, |r| Ok(!r.dialogs()?.is_empty() || stamp().is_some() && stamp() != before))?;
        } else {
            if !self.until(5.0, |r| {
                r.no_drive()?;
                Ok(r.dialogs()?.iter().any(|t| t.contains("Save Project As")))
            })? {
                let front = self.dialogs()?.pop().map_or(String::new(), |t| format!(" CubeMX shows {}.", q(&t)));
                return fail(format!("The window to save the project did not open.{front}"));
            }
            let Some(field) = self.all("Save Project As", |e| e.role == "text")?.into_iter().next() else { return fail("The field for the folder is not on screen.") };
            self.type_into(&field, &folder.to_string_lossy())?;
            self.until(2.0, |r| Ok(!r.dialogs()?.iter().any(|t| t.contains("Save Project As"))))?;
        }
        self.guard(&[])?;
        if !self.until(10.0, |r| Ok(stamp().is_some() && stamp() != before && !r.look_windows("")?.windows.is_empty()))? {
            return fail(format!("CubeMX did not write {target}."));
        }
        self.refresh()?;
        self.is_safe(target);
        (self.s.ioc, self.s.begun, self.sure) = (target.into(), None, true);
        self.s.untitled.clear();
        for (subject, chosen) in std::mem::take(&mut self.s.choices) {
            session::record(target, &format!("practice::{subject}"), &subject, &chosen, "ai_practice", "");
        }
        Ok(DONE)
    }

    fn generate(&mut self, supply: bool) -> R<Status> {
        self.refresh()?;
        let ioc = self.project_path("");
        let folder = Path::new(&ioc).parent().map(PathBuf::from).unwrap_or_default();
        let mut guessed = vec![];
        if !ioc.is_empty() && Path::new(&ioc).is_file() {
            self.backup()?;
            let found = session::audit(&ioc, &Ioc::read(Path::new(&ioc))?);
            if !found.is_empty() && self.s.practice && session::in_practice_folder(&ioc) {
                for (key, what, why) in &found {
                    session::record(&ioc, key, what, "proceed as configured", "ai_practice", "");
                    guessed.push(format!("{what}: {why}"));
                }
            } else if !found.is_empty() {
                return self.ask(Ask {
                    kind: "audit".into(),
                    subject: "Doubtful defaults before the code is generated".into(),
                    question: "These settings were left at a default that is often not meant. Generate the code like this, or change them first?".into(),
                    evidence: found.iter().map(|(_, what, why)| format!("- {what}: {why}")).collect::<Vec<_>>().join("\n"),
                    choices: vec!["proceed as configured".into(), "change them first".into()],
                    keys: found.into_iter().map(|(key, ..)| key).collect(),
                    ioc,
                    n: 0,
                });
            }
        }
        let before = compile::newest(&folder);
        // after an answer CubeMX goes on by itself, or it stops because the user said no: do not press it again
        let under_way = std::mem::take(&mut self.s.under_way);
        match self.named("push button", "GENERATE CODE")?.into_iter().next() {
            _ if under_way => {}
            Some(b) => self.click(&b)?,
            None => self.keys("alt+k")?,
        }
        let (mut worked, mut done, mut quiet) = (false, false, 0.0);
        loop {
            self.seen.clear();
            let Some(title) = self.dialogs()?.pop() else {
                // the last message comes a moment after the progress bar has gone
                if quiet == 0.0 {
                    quiet = self.w.now();
                }
                if done || self.w.now() - quiet > if worked { 2.5 } else { 4.0 } {
                    break;
                }
                self.w.sleep(0.1);
                continue;
            };
            quiet = 0.0;
            let (text, els) = self.read_dialog(&title)?;
            let names: Vec<String> = els.iter().filter(|e| e.role == "push button" && !e.name.is_empty() && e.is("enabled")).map(|e| e.name.clone()).collect();
            let flat = format!("{title} | {text}").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            if generated(&flat, &names) {
                self.press_in(&title, "Close")?;
                (worked, done) = (true, true);
            } else if !asks(&els) {
                worked = true; // a progress bar
                if self.w.now() > self.end {
                    self.s.under_way = true; // a firmware package can take many minutes to arrive
                    return Err(Stop::Later);
                }
                self.w.sleep(0.2);
            } else if flat.contains("not configured or wrong parameter values") {
                self.press_in(&title, "No")?; // code from wrong values is of no use to anyone
                self.settle(0.2)?;
                let after = text.rsplit("values").next().unwrap_or("");
                let where_: Vec<&str> = re!(r"\[([^\]]+)\]").captures_iter(after).filter_map(|m| m.get(1)).map(|m| m.as_str()).collect();
                return fail(format!("Not generated: CubeMX says that values are missing or wrong in {}. Correct them first.", if where_.is_empty() { "this project".into() } else { where_.join(", ") }));
            } else if supply && flat.contains("smps must be enabled") && self.s.practice && session::in_practice_folder(&ioc) {
                self.press_in(&title, "No")?;
                self.settle(0.2)?;
                let mut smps = parse_plan("PWR: Power Regulator=SMPS")?;
                self.number(&mut smps);
                self.op_set(&smps[0])?;
                session::record(&ioc, "practice::supply", "Power supply of the chip (CubeMX warned that SMPS is off)", "SMPS", "ai_practice", "");
                return self.generate(false);
            } else {
                self.s.under_way = true; // when this stops here, CubeMX waits in the middle of the work
                self.ask_dialog(&title, &text, &els)?;
                self.s.under_way = false;
            }
        }
        if Path::new(&ioc).is_file() {
            self.is_safe(&ioc); // CubeMX saves the project with the code
        }
        if done || compile::newest(&folder) > before {
            let saved = Ioc::read(Path::new(&ioc)).unwrap_or_default();
            self.doubts = compile::doubts(&compile::code(&folder), &saved);
            self.doubts.extend(check::loose_pins(&saved, &self.s.seen));
            self.doubts.extend(guessed);
            return Ok(DONE);
        }
        if under_way && !worked {
            return fail("Not generated: after the answer to its question CubeMX made no code.");
        }
        fail("The code was not generated: CubeMX showed no result and no file of the project changed.")
    }

    fn set_toolchain(&mut self, name: &str) -> R<Status> {
        self.project_page()?;
        let field = |r: &mut Self| -> R<Option<El>> { Ok(r.all("", |e| e.role == "combo box" && e.items.iter().any(|i| norm(i).contains("cmake")))?.into_iter().next()) };
        let Some(at) = self.wait(3.0, field)? else { return fail("The Toolchain / IDE list is not on screen.") };
        if norm(&at.value) == norm(name) {
            return Ok(SAME);
        }
        let choice = self.pick_of(&at, name)?;
        self.guard(&[])?;
        if !self.until(1.5, |r| Ok(field(r)?.is_some_and(|f| norm(&f.value) == norm(&choice))))? {
            return fail(format!("The toolchain did not become {choice}."));
        }
        Ok(DONE)
    }

    /// Compile what was generated; one error or warning is enough to say 'not clean'.
    fn op_build(&mut self) -> R {
        if self.s.stale {
            return fail("Not compiled: the code was not generated.");
        }
        self.todo("build", None, &mut |r| {
            let ioc = r.locate()?;
            if ioc.is_empty() {
                return fail("Not compiled: the file of the open project is not known. Add a save line, or a line: open <path of the .ioc>.");
            }
            r.sign("compiling the project", 480);
            let got = r.w.compile(Path::new(&ioc).parent().unwrap_or(Path::new("")))?;
            r.built = Some(got.clone());
            if got.ok {
                return Ok(DONE);
            }
            let said: Vec<String> = got.found.iter().take(12).map(|f| format!("{} {} {}", f.kind, f.at, f.what).replace("  ", " ")).collect();
            fail(format!("{} errors, {} warnings: {}", got.errors, got.warnings, said.join(" | ")))
        })
    }

    fn op_lesson(&mut self, step: &Step) -> R {
        let ioc = self.project_path("");
        let ioc = if ioc.is_empty() { Ioc::default() } else { Ioc::read(Path::new(&ioc))? };
        self.todo("lesson", None, &mut |r| Ok(learn::learn(step, &r.s.failures, &ioc).map(|_| DONE)?))
    }

    // ---- the whole plan ---------------------------------------------------------------------------------------------

    /// Before the save: once more what failed, now that the rest of the plan is in place. False when the time is up.
    fn second_round(&mut self, end: f64) -> R<bool> {
        let left = |r: &Self| r.s.failed.iter().filter(|f| !f.old).count();
        let before = left(self);
        if !self.once_more(end)? {
            return Ok(false);
        }
        if left(self) > 0 && left(self) < before {
            // what works now may be what another one of them has waited for
            self.s.failed.iter_mut().filter(|f| !f.old).for_each(|f| f.tried = false);
            return self.once_more(end);
        }
        Ok(true)
    }

    fn once_more(&mut self, end: f64) -> R<bool> {
        let mut some = false; // one at least, or with little time `run continue` would never come to an end
        while let Some(f) = self.s.failed.iter().find(|f| !f.old && !f.tried && (!hopeless(&f.why) || waits(&f.why))).cloned() {
            if std::mem::replace(&mut some, true) && self.w.now() > end {
                return Ok(false);
            }
            let n = self.receipts.len();
            self.round = if f.redo.kind == "set" && f.redo.opts.len() == 1 { Round::OneSetting } else { Round::Line };
            let done = self.op(&f.redo);
            self.round = Round::First;
            match done {
                Err(Stop::Fail(why)) => self.receipts.push(Receipt { step: f.step.clone(), status: BAD, message: why }),
                other => other?,
            }
            let line: Vec<Failed> = self.s.failed.iter().filter(|x| x.redo.id == f.redo.id && !x.tried).cloned().collect(); // one line, several receipts
            self.s.failed.retain(|x| !line.contains(x));
            let was = |r: &Receipt| r.status == BAD && line.iter().any(|x| x.step == r.step);
            let bad = self.receipts[n..].iter().any(|r| r.status == BAD);
            // by now it can fit several groups, and that is what the lines after it have to know
            let unclear = self.receipts[n..].iter().find(|r| r.message.contains(UNCLEAR)).map(|r| r.message.clone());
            if !bad {
                for r in &mut self.receipts[n..] {
                    r.step += " (worked at the end)";
                }
            }
            if !bad || unclear.is_some() {
                let mut i = 0;
                self.receipts.retain(|r| {
                    i += 1;
                    i > n || !was(r)
                });
            } else if self.receipts[..n].iter().any(was) {
                self.receipts.truncate(n); // said already
            }
            if bad {
                if !self.s.failed.iter().any(|x| x.tried && x.step == f.step) {
                    self.s.failed.push(Failed { tried: true, why: unclear.unwrap_or(f.why.clone()), ..f });
                }
                continue;
            }
            for x in &line {
                self.solved(x.log, "worked after the rest of the plan");
            }
        }
        Ok(true)
    }

    /// The project is saved: keep what was learned and write the log line.
    fn finish_run(&mut self, ioc: &Ioc) {
        let new: Vec<Rule> = std::mem::take(&mut self.s.learned);
        let said = learn::keep(&new, ioc);
        self.learned_now.extend(said);
        let now = self.w.now();
        let mut run: Run = std::mem::take(&mut self.s.run);
        if self.s.reopened {
            for f in run.failed.iter_mut().filter(|f| f.solved.is_empty() && !self.receipts.iter().any(|r| r.status == BAD && r.step == f.step)) {
                f.solved = "worked after the project was opened again".into();
            }
        }
        let failed: Vec<Value> = run.failed.iter().map(|f| json!({"step": f.step, "why": f.why, "solved": f.solved})).collect();
        learn::log(&json!({"date": learn::now_utc(), "chip": ioc.text("Mcu.CPN"), "cubemx": ioc.text("MxCube.Version"), "steps": run.steps, "seconds": (run.seconds + now - self.mark).round(), "calls": run.calls, "restarts": self.s.restarts, "failed": failed, "learned": self.learned_now}));
        self.mark = now;
    }

    /// Do the plan. False when the time is up first; `continue` does the rest, also after a question.
    pub fn run(&mut self, text: &str, seconds: f64) -> R<bool> {
        self.mark = self.w.now();
        self.s.run.calls += 1;
        let end = self.w.now() + seconds;
        self.end = end;
        let mut taken = false;
        let mut done = loop {
            let got = if taken { Ok(true) } else { self.take(text) };
            let done = got.and_then(|go| if go { self.work(end) } else { Ok(true) });
            let Err(Stop::Gone(how)) = done else { break done };
            if let Err(stop) = self.recover(how) {
                break Err(stop);
            }
            taken = true;
        };
        self.s.run.seconds += self.w.now() - self.mark;
        if let Err(Stop::Busy | Stop::Later) = done {
            self.busy = matches!(done, Err(Stop::Busy));
            done = Ok(false);
        }
        let asks = self.s.pending.is_some();
        self.w.sign(if asks { "The AI waits for your answer: here in this window, or in the chat" } else { "" }, asks, 3600);
        done
    }

    /// Read the plan, or what is left of the last one. False when nothing of it is to be done.
    fn take(&mut self, text: &str) -> R<bool> {
        if norm(text) == "continue" {
            if self.s.rest.is_none() {
                return fail("Nothing to continue; send a plan.");
            }
            self.going = true;
            if self.s.token != self.w.token() {
                self.start_over()?; // CubeMX was closed in between
                return Ok(true);
            }
            let failed = std::mem::take(&mut self.s.bad); // still so, unless it works now
            self.receipts.extend(failed.into_iter().map(|(step, message)| Receipt { step, status: BAD, message }));
            let at_start = self.s.rest.iter().any(|(r, _)| r.first().is_some_and(|s| STARTS.contains(&s.kind.as_str())));
            if self.other_project()? && !at_start {
                self.start_over()?; // the rest of the plan must not land in a project that the user has opened since
            }
            return Ok(true);
        }
        let steps = parse_plan(text)?;
        if steps.is_empty() {
            return fail("The plan is empty.");
        }
        if self.s.token != self.w.token() {
            // another CubeMX: what is remembered is about projects that are no longer open
            let Session { ids, failures, shown_traps, run, safe, .. } = std::mem::take(&mut self.s);
            self.s = Session { token: self.w.token(), ids, failures, shown_traps, run, safe, ..Default::default() };
        }
        self.going = false;
        self.s.bad.clear();
        self.s.under_way = false;
        let practice = match steps.iter().rfind(|s| s.kind == "practice") {
            Some(s) => Some(tick("practice", first(&[&s.target, "on"]))? == "true"),
            None => None,
        };
        let mut steps: Vec<Step> = steps.into_iter().filter(|s| s.kind != "practice").collect();
        self.target = steps.iter().find(|s| s.kind == "save").map_or(String::new(), |s| full(&s.target));
        let before = (self.s.rest.clone(), self.s.all.clone(), self.s.first, self.s.judged.clone());
        self.s.first = self.s.ids + 1;
        // what an earlier plan could not do is for the AI to correct, also after a crash
        let since = self.s.seen.iter().map(|s| s.id).min().unwrap_or(self.s.first);
        self.s.judged.retain(|n, _| *n >= since);
        self.s.judged.extend(self.s.failed.iter().filter(|f| f.redo.kind == "set" && f.redo.opts.len() == 1).map(|f| (f.redo.id, f.why.clone())));
        self.number(&mut steps);
        self.keep_plan(&steps); // before the first look: CubeMX may hang right now
        if self.other_project()? {
            // the user has opened it: nothing that is remembered holds for it
            self.not_ours();
            self.s.ioc.clear();
            self.s.untitled.clear();
        }
        let chip = match steps.iter().find(|s| ["new", "open"].contains(&s.kind.as_str())) {
            Some(s) if s.kind == "new" => s.target.to_uppercase(),
            Some(s) => Ioc::read(Path::new(&full(&s.target))).map(|i| i.text("Mcu.UserName").to_string()).unwrap_or_default(),
            None => self.part(),
        };
        if let Ok(known) = self.w.chip(&chip) {
            let wrong: Vec<Receipt> = steps.iter().filter(|s| s.kind == "pin").filter_map(|s| Some(Receipt { step: s.line.clone(), status: BAD, message: wrong_pin(&known, s)? })).collect();
            let lines: Vec<String> = wrong.iter().map(|r| r.step.clone()).collect();
            // sent once more all the same: the AI may know better than ST's files
            if !lines.iter().all(|l| self.s.refused.contains(l)) {
                (self.s.refused, self.refused, self.receipts) = (lines, true, wrong);
                (self.s.rest, self.s.all, self.s.first, self.s.judged) = before;
                return Ok(false);
            }
            let modes: Vec<String> = steps.iter().filter(|s| s.kind == "set").map(|s| s.name().to_uppercase()).collect();
            for s in steps.iter_mut().filter(|s| s.kind == "pin" && one_place(&known, s) && modes.iter().any(|ip| check::is_of(&s.func().to_uppercase(), ip))) {
                s.rank = PLACED;
            }
            steps.sort_by(|a, b| a.rank.total_cmp(&b.rank));
        }
        self.s.refused.clear();
        self.s.modes_set.clear();
        if practice == Some(true) {
            if self.target.is_empty() || steps.first().is_some_and(|s| s.kind == "open") || self.main.title.contains('*') {
                self.same_project()?;
            }
            let at = if self.target.is_empty() { self.project_path("") } else { self.target.clone() };
            if !session::in_practice_folder(&at) {
                (self.s.rest, self.s.all, self.s.first, self.s.judged) = before;
                return fail("'practice on' only works for a project saved inside a folder called 'practice'.");
            }
        }
        self.s.practice = practice.unwrap_or(self.s.practice);
        for f in &mut self.s.failed {
            f.old = true; // the AI decides about those; a second try belongs to its own plan
        }
        let mut steps = learn::apply(steps, &chip, &learn::rules());
        self.number(&mut steps); // a line that a rule has split is two steps
        self.keep_plan(&steps);
        (self.s.reopened, self.s.restarts) = (false, 0);
        self.s.answers.clear();
        Ok(true)
    }

    /// A number for every line, and one for each of its settings.
    fn number(&mut self, steps: &mut [Step]) {
        for s in steps {
            s.id = self.s.id();
            self.s.ids += s.opts.len() as u64;
        }
    }

    fn keep_plan(&mut self, steps: &[Step]) {
        self.s.all = steps.iter().filter(|s| !["new", "open", "lesson"].contains(&s.kind.as_str())).cloned().collect();
        self.s.rest = Some((steps.to_vec(), self.target.clone()));
    }

    fn work(&mut self, end: f64) -> R<bool> {
        let (steps, target) = self.s.rest.clone().unwrap_or_default();
        (self.steps, self.target) = (steps.clone(), target);
        if self.w.user_idle() < 2.0 {
            self.step_aside()?;
        }
        self.sign("reading the window", 15);
        self.refresh()?;
        self.until(60.0, |r| Ok(r.dialogs()?.iter().all(|t| !t.is_empty())))?; // a project that is still loading
        let open = self.dialogs()?;
        // a step that was interrupted by a question goes on in its own window
        let its_own = steps.first().zip(open.last()).is_some_and(|(s, t)| match s.kind.as_str() {
            "new" => t.starts_with("New Project") || REFRESH.iter().any(|(r, _)| r == t),
            "open" | "reopen" => t == CHOOSER,
            "generate" => self.s.under_way,
            _ => false,
        });
        if !open.is_empty() && !its_own {
            self.guard(&[])?; // an answered question may let a new project load
            self.until(30.0, |r| Ok(r.dialogs()?.is_empty()))?;
            self.settle(0.2)?;
        }
        self.refresh()?;
        let starts = |s: Option<&Step>| s.is_some_and(|s| STARTS.contains(&s.kind.as_str()));
        if !starts(steps.first()) && !self.same_project()? {
            return self.work(end);
        }
        if let Err(stop) = self.check_target(&steps) {
            if matches!(stop, Stop::Fail(_)) {
                self.s.rest = None;
            }
            return Err(stop);
        }
        if !starts(steps.first()) {
            self.backup()?;
        }
        for (i, step) in steps.iter().enumerate() {
            self.s.rest = Some((steps[i..].to_vec(), self.target.clone()));
            self.refresh()?;
            if i > 0 {
                self.going = true;
                if !starts(Some(step)) && !self.same_project()? {
                    return self.work(end); // the user has opened another one
                }
            }
            self.s.bad = self.receipts.iter().filter(|r| r.status == BAD).map(|r| (r.step.clone(), r.message.clone())).collect();
            self.s.save(); // a command that is stopped from outside can go on here
            if i > 0 && self.w.now() > end {
                return Ok(false);
            }
            let blind = self.blind();
            if blind && self.s.reopened {
                return Err(Stop::Gone(Health::Stuck)); // opening the project again did not help
            }
            if blind && step.kind != "save" {
                if !steps[i..].iter().any(|s| s.kind == "save") {
                    return fail("The pages of CubeMX stay empty, which is a fault of CubeMX. Send the lines again together with the save line: the project is then saved and opened again, and the work goes on.");
                }
                continue; // all lines are done again after the project was saved and opened again
            }
            // code is made without a save line too
            if ["save", "generate"].contains(&step.kind.as_str()) && !blind {
                if !self.second_round(end)? {
                    return Ok(false);
                }
                if step.kind == "save" {
                    self.todo("check values", None, &mut |r| r.check_errors())?;
                }
            }
            let (mut tries, mut entry) = (0, 0);
            loop {
                let n = self.receipts.len();
                match self.op(step) {
                    Ok(()) => {
                        if tries > 0 {
                            self.solved(entry, "tried again at once");
                        }
                        break;
                    }
                    Err(Stop::Fail(why)) => {
                        if self.receipts.last().is_some_and(|r| r.message == why) {
                            break; // it had its tries
                        }
                        tries += 1;
                        if tries == 1 {
                            entry = self.note_failure(&step.line, &why);
                        }
                        if tries < TRIES && !hopeless(&why) {
                            self.receipts.truncate(n);
                            match self.calm(tries, false) {
                                Err(Stop::Fail(_) | Stop::Interrupted) => {}
                                other => other?,
                            }
                            continue;
                        }
                        self.receipts.push(Receipt { step: step.line.clone(), status: BAD, message: why.clone() });
                        if ["set", "pin", "clock", "irq", "dma"].contains(&step.kind.as_str()) {
                            self.s.failed.push(Failed { step: step.line.clone(), why, redo: step.clone(), tried: false, old: false, log: entry });
                        }
                        break;
                    }
                    Err(stop) => return Err(stop),
                }
            }
            if ["new", "open"].contains(&step.kind.as_str()) && self.receipts.last().is_some_and(|r| r.status == BAD) {
                self.s.rest = None;
                self.steps.truncate(i);
                return Ok(true); // everything after this would land in the wrong project
            }
            if step.kind == "save" && self.stuck() {
                let again = Step { kind: "reopen".into(), target: self.target.clone(), line: "open the saved project again and check every line".into(), ..Default::default() };
                (self.s.reopened, self.spoiled) = (true, false);
                self.s.failed.clear();
                self.forget_failed(); // each of these lines gets its answer in the next round
                self.s.rest = Some(([vec![again], self.s.all.clone()].concat(), self.target.clone()));
                return if self.w.now() > end { Ok(false) } else { self.work(end) };
            }
        }
        if !self.second_round(end)? {
            self.s.rest = Some((vec![], self.target.clone()));
            return Ok(false);
        }
        self.s.rest = None;
        Ok(true)
    }

    /// CubeMX is gone or hangs. Start it again and do the work again, if the work is ours.
    fn recover(&mut self, how: Health) -> R {
        if how == Health::Closed {
            return fail("The user closed CubeMX, so nothing more was done. If the work should go on: stm32mx run continue. It opens CubeMX again and repeats what was not saved.");
        }
        if how == Health::Stuck && !(self.s.ours && self.w.only_ours()) {
            return self.ask(Ask {
                kind: "hangs".into(),
                subject: "CubeMX hangs".into(),
                question: format!("CubeMX {}. End it and start it again? What was not saved in the open project is lost.", if self.blind() { "does not open its pages any more" } else { "has not reacted for 3 minutes" }),
                evidence: format!("Open project: {}", self.main.title),
                choices: vec!["end it and start again".into(), "wait".into()],
                ..Default::default()
            });
        }
        if self.s.restarts >= RESTARTS {
            return fail(format!("CubeMX stopped {} times in this plan. Send a smaller plan, or ask the user to look at the CubeMX window.", RESTARTS + 1));
        }
        self.s.restarts += 1;
        self.w.restart()?;
        let id = self.s.id();
        self.s.run.failed.push(Entry { id, step: "CubeMX".into(), why: if how == Health::Stuck { "it hung" } else { "it ended by itself" }.into(), solved: "started again".into() });
        self.receipts.push(Receipt { step: "CubeMX stopped; it was started again and the work repeated".into(), status: "ok", message: String::new() });
        self.start_over()
    }

    /// Our project is not open (a new CubeMX, or the user has opened another one): open its file, or make the new one
    /// again, then every line since.
    fn start_over(&mut self) -> R {
        let (left, target) = self.s.rest.clone().unwrap_or_default();
        let at_start = left.first().filter(|s| ["new", "open"].contains(&s.kind.as_str()));
        let first = match (at_start, &self.s.begun) {
            (Some(s), _) => s.clone(), // it had not come that far
            (_, Some(new)) => new.clone(),
            _ if Path::new(&self.s.ioc).is_file() => Step { kind: "open".into(), target: self.s.ioc.clone(), line: format!("open {}", self.s.ioc), ..Default::default() },
            _ => return fail("The project of this plan is not open any more, and it is not known where its file is. Nothing was clicked. Ask the user, then send the whole plan again with its new or open line."),
        };
        // the lines of earlier plans too, unless this plan starts with a project of its own
        let earlier = self.s.seen.iter().filter(|s| at_start.is_none() && !self.s.all.iter().any(|a| a.id == s.id)).cloned();
        let mut lines: Vec<Step> = earlier.chain(self.s.all.iter().cloned()).collect();
        lines.sort_by(|a, b| a.rank.total_cmp(&b.rank));
        self.s.all = lines.clone(); // it can happen once more before all is saved
        let ours = self.s.ours;
        self.fresh_project();
        self.s.untitled.clear();
        self.s.title.clear();
        self.s.bad.clear();
        self.s.under_way = false;
        self.forget_failed(); // each of these lines gets a new answer
        (self.s.token, self.s.ours, self.sure) = (self.w.token(), ours, false);
        self.s.rest = Some(([vec![first], lines].concat(), target));
        self.seen.clear();
        Ok(())
    }

    /// The answer for the AI.
    pub fn answer(&mut self, end: R<bool>, seconds: f64) -> Value {
        let mut out = serde_json::Map::new();
        let bad = self.still_bad(); // not what failed in an earlier command and works now
        self.receipts.retain(|r| r.status != BAD || bad.contains(r));
        self.s.failures.extend(bad.iter().map(|r| format!("{}: {}", r.step, r.message)));
        let over = self.s.failures.len().saturating_sub(60);
        self.s.failures.drain(..over);
        let mut put = |k: &str, v: Value| {
            out.insert(k.into(), v);
        };
        let has_save = self.steps.iter().any(|s| s.kind == "save");
        match (&end, &self.s.pending) {
            (Err(Stop::Ask), Some(ask)) => {
                for (k, v) in ask.show().as_object().into_iter().flatten() {
                    put(k, v.clone());
                }
            }
            (Err(Stop::Fail(why)), _) => {
                put("status", json!(BAD));
                put("error", json!(why));
            }
            (done, _) => {
                put("status", json!(if !matches!(done, Ok(true)) { "not_finished" } else if bad.is_empty() { DONE } else { BAD }));
                let next = if self.busy {
                    "The user is working in the CubeMX window, so nothing more was clicked. Tell them, then: stm32mx run continue".into()
                } else if !matches!(done, Ok(true)) {
                    let left: Vec<String> = self.s.rest.iter().flat_map(|(s, _)| s.iter().map(|s| s.line.clone())).collect();
                    format!("Not finished yet. Run now: stm32mx run continue. It does: {}", if left.is_empty() { "a second try of the failed lines".into() } else { left.join(" | ") })
                } else if self.refused {
                    "Nothing was clicked: by ST's files the lines under not_done cannot work on this chip. Correct them, or ask the user when they named the pin, and send the whole plan again.".into()
                } else if self.receipts.iter().any(|r| r.status == "skipped") {
                    "Everything else is done, but no code was made. Correct the lines under not_done and send only those, then the save line and build again.".into()
                } else if !bad.is_empty() {
                    "Everything else is done. Correct the lines under not_done and send only those, then the save line (and build) again.".into()
                } else if self.receipts.iter().any(|r| r.status == "differs") {
                    "The saved file differs from a line you sent earlier (see 'differs'). Send that line again unless you changed it on purpose since.".into()
                } else if self.built.is_none() && has_save {
                    "Not compiled yet, so errors and warnings are unknown. Unless the user does not want code: stm32mx run build".into()
                } else {
                    String::new()
                };
                if !next.is_empty() {
                    put("next", json!(next));
                }
            }
        }
        if !bad.is_empty() {
            put("not_done", bad.iter().map(|r| json!({"step": r.step, "why": r.message})).collect());
        }
        // a long list of what was right already helps nobody
        let same = self.receipts.iter().filter(|r| r.status == SAME).count();
        let brief = same > 30;
        let mut said: Vec<Value> = self.receipts.iter().filter(|r| !brief || r.status != SAME).map(|r| json!(format!("{}: {}", r.status, r.step))).collect();
        said.extend(brief.then(|| json!(format!("{SAME}: {same} more"))));
        put("steps", said.into());
        if self.s.rest.is_some() {
            self.s.bad = bad.iter().map(|r| (r.step.clone(), r.message.clone())).collect();
        }
        let left = self.s.rest.as_ref().map_or(0, |(s, _)| s.len());
        // also those of a command that was stopped from outside, before its answer
        let done = |s: &&Step| !["new", "open", "reopen", "save", "generate", "build", "lesson"].contains(&s.kind.as_str());
        let to_do: Vec<u64> = self.s.rest.iter().flat_map(|(s, _)| s.iter().map(|s| s.id)).collect();
        let before = self.s.all.iter().filter(|s| self.going && !to_do.contains(&s.id) && !self.s.seen.iter().any(|o| o.id == s.id) && !self.steps.iter().any(|o| o.id == s.id));
        let done_now: Vec<Step> = before.chain(self.steps.iter().take(self.steps.len().saturating_sub(left))).filter(done).cloned().collect();
        self.s.seen.extend(done_now);
        if self.saved {
            put("saved_file", json!(self.s.ioc));
            if let Ok(ioc) = Ioc::read(Path::new(&self.s.ioc)) {
                put("saved_file_says", json!(ioc_lines(&ioc, &self.s.seen)));
                let (open, rates, warnings) = check::by_chip(Some(&*self.w), &ioc, |irqs, names| {
                    let open: Vec<String> = check::compare(&ioc, &self.s.seen, irqs, names).into_iter().filter(|(_, v)| *v == Verdict::Open).map(|(s, _)| s.line).collect();
                    (open, check::rates(&ioc, names), check::warnings(&ioc, names))
                });
                put("note", json!(if open.is_empty() { check::NOTE.into() } else { format!("{}{} They were seen on the screen only.", check::NOTE, check::OPEN) }));
                if !open.is_empty() {
                    put("not_verified", json!(open));
                }
                put("rates", json!(rates));
                self.doubts.extend(warnings);
            }
            self.s.seen.clear();
        }
        if !self.doubts.is_empty() {
            put("doubts", json!(self.doubts));
        }
        if let Some(b) = &self.built {
            put("build", serde_json::to_value(b).unwrap_or_default());
        }
        if !self.learned_now.is_empty() {
            put("learned", json!(self.learned_now));
        }
        put("project", json!(self.main.title));
        put("seconds", json!((seconds * 10.0).round() / 10.0));
        Value::Object(out)
    }
}

/// Does a dialog wait for an answer? One that offers only Cancel or Pause is a progress bar, but a licence has two
/// answers above a Finish button that is grey until one is chosen.
fn asks(els: &[El]) -> bool {
    els.iter().any(|e| e.is("enabled") && (e.role == "radio button" || e.role == "push button" && !["", "cancel", "pause"].contains(&norm(&e.name).as_str())))
}

/// The words of a text that CubeMX writes as a web page. The user reads them in a question.
fn plain(text: &str) -> String {
    if !text.contains("<html") {
        return text.into();
    }
    let words = re!(r"(?s)<head>.*?</head>|<[^>]*>|&#160;|&nbsp;").replace_all(text, " ").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Something that CubeMX only says: one button, also counting those that are greyed out, nothing to choose from or to
/// fill in, and no word of trouble. The answer passes it on.
fn is_notice(text: &str, els: &[El], buttons: &[String]) -> bool {
    let choice = els.iter().any(|e| ["radio button", "check box", "combo box"].contains(&e.role.as_str()) || e.role == "text" && e.is("editable"))
        || els.iter().filter(|e| e.role == "push button" && !e.name.is_empty()).count() > 1;
    let trouble = re!(r"(?i)error|fail|problem|invalid|conflict|wrong|missing|lost|remov|reset|unable|cannot|can.t|could not|not (?:found|possible|allowed|supported|available)");
    matches!(buttons, [one] if ["ok", "close"].contains(&norm(one).as_str())) && !choice && !session::must_ask_user(text) && !trouble.is_match(text)
}

/// The message after code generation: Open Folder, Open Project, Close.
fn generated(flat: &str, buttons: &[String]) -> bool {
    let has = |n: &str| buttons.iter().any(|b| norm(b) == n);
    flat.contains("successfully generated") && has("close") && !has("yes")
}

/// Does the title's name of a chip (`STM32U575ZITxQ`, x for any) stand for this part number? What the part has more
/// than the name must not be the name of another chip: `STM32U575ZITx` is not STM32U575ZIT6Q.
pub fn is_chip(shown: &str, part: &str, exists: impl Fn(&str) -> bool) -> bool {
    let part = part.strip_suffix("TR").unwrap_or(part); // sold on a reel
    let Some(rest) = part.get(shown.len()..).filter(|_| !shown.is_empty()) else { return false };
    shown.chars().zip(part.chars()).all(|(s, p)| s == 'x' || s == p) && (rest.is_empty() || !exists(&format!("{shown}{rest}")))
}

/// CubeMX's error colour (a small cross, or the text of a bad value) in a part of the screen.
fn pink(img: &Picture, corner: Rect, [l, t, r, b]: [i32; 4]) -> bool {
    let bad = |p: [u8; 3]| {
        let [r, g, b] = p.map(i32::from);
        r > 225 && r - g > 30 && b - g > 15
    };
    (t..b).flat_map(|y| (l..r).map(move |x| (x, y))).filter(|(x, y)| bad(img.at(x - corner.x, y - corner.y))).count() >= 4
}

/// A list, or a field with arrows that goes through one, such as the 'Address' of FMC.
fn has_list(e: &El) -> bool {
    ["combo box", "spin box"].contains(&e.role.as_str())
}

/// Does this row of a Mode pane stand below all of these headings? The helper gives them as `Group 4` or `HS > HID`.
fn below(e: &El, above: &str) -> bool {
    above.split('>').map(norm).filter(|a| !a.is_empty()).all(|a| e.col_header.split('>').any(|h| norm(h) == a))
}

/// `Group > Name` for a name with or without its group.
fn in_group(group: &str, key: &str) -> String {
    let name = key.rsplit('>').next().unwrap_or(key).trim();
    if group.is_empty() { key.into() } else { format!("{group} > {name}") }
}

/// `Mode > Name` is the setting of the Mode pane when a parameter has the same name.
fn bare(key: &str) -> &str {
    key.split_once('>').filter(|(above, _)| norm(above) == "mode").map_or(key, |(_, name)| name.trim())
}

/// How sure it is that a control of the Mode pane is the one that a line means.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fit {
    Sure,
    /// The others with its name are greyed out.
    Only,
    /// It has the value, or it is the only one to switch off.
    There,
    /// The first of several that are free.
    Guess,
    /// All of them have the value.
    All,
    /// None of them offers the value, or all are greyed out.
    No,
}

fn label(e: &El) -> &str {
    if has_list(e) { &e.row_label } else { &e.name }
}

/// Does this control show the value already?
fn holds(e: &El, val: &str) -> bool {
    if has_list(e) { same_value(&e.value, val) || best(&e.items, val).is_ok_and(|i| same_value(&e.items[i], &e.value)) } else { (e.checked_state == "true") != is_off(val) }
}

fn unclear<T>(rows: &[El], key: &str, hits: &[usize]) -> R<T> {
    let names = hits.iter().map(|i| &rows[*i]).map(|e| [e.col_header.as_str(), label(e)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" > "));
    fail(format!("{} {UNCLEAR}: {}", q(key), list(&names.collect::<Vec<_>>())))
}

/// The one that is meant of these controls, which can all take the value. While none is in use it is the first, such as
/// the first bank of an FMC. What is in use is never overwritten by a guess.
fn one_of(rows: &[El], key: &str, val: &str, hits: Vec<usize>) -> R<Option<(usize, Fit)>> {
    let on: Vec<usize> = hits.iter().copied().filter(|i| rows[*i].is("enabled")).collect();
    let free = if on.is_empty() { &hits } else { &on };
    let used: Vec<usize> = free.iter().copied().filter(|i| if has_list(&rows[*i]) { !rows[*i].value.is_empty() && !is_off(&rows[*i].value) } else { rows[*i].checked_state == "true" }).collect();
    let there = used.iter().find(|i| if is_off(val) { used.len() == 1 } else { holds(&rows[**i], val) });
    Ok(Some(match (&hits[..], &free[..], there) {
        ([], ..) => return Ok(None),
        ([i], ..) => (*i, Fit::Sure),
        (_, [i], _) => (*i, Fit::Only),
        (_, [i, ..], _) if on.is_empty() => (*free.iter().find(|i| !holds(&rows[**i], val)).unwrap_or(i), Fit::No),
        (_, [i, ..], _) if free.iter().all(|i| holds(&rows[*i], val)) => (*i, Fit::All),
        (.., Some(i)) => (*i, Fit::There),
        (_, [i, ..], _) if used.is_empty() => (*i, Fit::Guess),
        _ => return unclear(rows, key, free),
    }))
}

/// The control that is meant among these rows of a Mode pane, and how sure that is. `Group 4 > Sampling` stands
/// below the heading 'Group 4'; of several with one name it is one that offers the value.
fn control(rows: &[El], key: &str, val: &str, names: Option<&Names>) -> R<Option<(usize, Fit)>> {
    let (above, name) = key.rsplit_once('>').unwrap_or(("", key));
    let k = norm(name);
    let of = |test: &dyn Fn(&str) -> bool| -> Vec<usize> { (0..rows.len()).filter(|i| rows[*i].role != "tree item" && (test(&rows[*i].name) || test(&rows[*i].row_label)) && below(&rows[*i], above)).collect() };
    let mut hits = of(&|t| norm(t) == k);
    // not 'Address valid' for an 'Address' that CubeMX does not show now
    if hits.is_empty() && !names.is_some_and(|n| n.has_field(name)) {
        hits = of(&|t| norm(t).starts_with(&k) && whole_numbers(t, name));
    }
    let labels: BTreeSet<&str> = hits.iter().map(|i| label(&rows[*i])).collect();
    if labels.len() > 1 {
        return fail(format!("{} matches several names: {}", q(key), list(&labels.into_iter().collect::<Vec<_>>())));
    }
    let offers = |e: &El| !has_list(e) || e.items.is_empty() || val.is_empty() || is_off(val) || best(&e.items, val).is_ok();
    let offered = one_of(rows, key, val, hits.iter().copied().filter(|i| offers(&rows[*i])).collect())?;
    Ok(offered.or(hits.first().map(|i| (*i, Fit::No))))
}

/// The tab of one DMA channel.
fn is_channel(tab: &str) -> bool {
    re!(r"^CH\d+$").is_match(tab)
}

fn no_pin(chip: &Chip, pin: &str) -> String {
    let port: Vec<&str> = chip.pins.iter().map(|(n, ..)| pin_of(n)).filter(|n| n.starts_with(pin.get(..2).unwrap_or("P")) && re!(r"^P[A-Z]\d").is_match(n)).collect();
    format!("This {} chip has no pin {pin}. This port has: {}", chip.package, list(&port))
}

/// Is this the only pin of the chip with that signal? Then its mode puts it there, which saves a click in the list of the pin.
fn one_place(chip: &Chip, step: &Step) -> bool {
    let (pin, func) = pin_wish(chip, step);
    let on: BTreeSet<&str> = chip.pins.iter().filter(|(.., f)| f.contains(&func)).map(|(n, ..)| pin_of(n)).collect();
    on.into_iter().eq([pin.as_str()])
}

/// The pin of a line and its function as CubeMX writes it.
fn pin_wish(chip: &Chip, step: &Step) -> (String, String) {
    let mut pin = step.name().to_uppercase();
    let has = |pin: &str| chip.pins.iter().any(|(n, ..)| pin_of(n) == pin);
    if !has(&pin) && has(&format!("{pin}_C")) {
        pin += "_C";
    }
    let func = match norm(step.func()).as_str() {
        "output" => "GPIO_Output".into(),
        "input" => "GPIO_Input".into(),
        "analog" => "GPIO_Analog".into(),
        "exti" => format!("GPIO_EXTI{}", pin.get(2..).unwrap_or("").trim_end_matches("_C")),
        _ => step.func().to_string(),
    };
    (pin, func)
}

/// Why this line cannot work on the chip, from ST's files; nothing when they allow it.
fn wrong_pin(chip: &Chip, step: &Step) -> Option<String> {
    let (pin, func) = pin_wish(chip, step);
    let of = |p: &str| chip.pins.iter().filter(|(n, ..)| pin_of(n) == p).flat_map(|(.., f)| f.clone()).collect::<BTreeSet<String>>().into_iter().collect::<Vec<_>>();
    let can = of(&pin);
    if can.is_empty() {
        return Some(no_pin(chip, &pin));
    }
    if func.is_empty() || pin_function(&can, &func).is_ok() {
        return None;
    }
    let mut other: Vec<&str> = chip.pins.iter().filter(|(.., f)| pin_function(f, &func).is_ok()).map(|(n, ..)| pin_of(n)).collect();
    other.dedup();
    let there = if other.is_empty() { format!("no pin of this chip has {func}") } else { format!("{func} is on {}", other.join(", ")) };
    Some(format!("{pin} cannot be {func}: {there}. {pin} can be: {}", list(&can)))
}

/// Pins on one side of the chip, and the pixels from one to the next.
fn pin_pitch(chip: &Chip, [l, t, r, b]: [f64; 4]) -> Option<(i32, f64)> {
    let side = re!(r"QF[PN]\w*?(\d+)").captures(&chip.package)?[1].parse::<i32>().ok()? / 4;
    Some((side, ((r - l) + (b - t)) / 2.0 / (side as f64 + 3.5)))
}

/// True when the measured chip is cut off by a canvas edge or a square QFP/QFN drawing is non-square.
fn chip_clipped(chip: &Chip, area: [i32; 4], drawn: [i32; 4], balls: bool, img: Option<&Picture>) -> bool {
    let right_cut = drawn[2] >= area[2] && img.is_none_or(|pic| (drawn[1]..drawn[3]).any(|y| pic.at(area[2], y) != [255, 255, 255]));
    let edge = drawn[0] <= area[0] || drawn[1] <= area[1] || right_cut || drawn[3] >= area[3];
    let non_square = !balls && pin_pitch(chip, drawn.map(f64::from)).is_some() && ((drawn[2] - drawn[0]) - (drawn[3] - drawn[1])).abs() > 16;
    edge || non_square
}

/// The box around all pins; around the whole chip when its pins are balls. Their colours are mixed with the grey of the chip.
fn chip_box(img: &Picture, [x0, y0, x1, y1]: [i32; 4], balls: bool) -> Option<[i32; 4]> {
    let white = |x, y| img.at(x, y) == [255, 255, 255];
    let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, -1, -1);
    for y in y0..y1 {
        for x in (x0..x1).filter(|x| if balls { !white(*x, y) } else { PIN_COLOURS.contains(&img.at(*x, y)) }) {
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
        }
    }
    if balls && r > 0 {
        b = (t..b).rev().find(|y| !white(l + 3, *y))? + 1; // the name of the package stands below it
    }
    (r > 0).then_some([l, t, r, b])
}

/// Packages whose pins are drawn on the grey chip body (UFQFPN, VFQFPN, UQFN, VQFPN) rather than outside it.
fn is_qfn(package: &str) -> bool {
    package.contains("QFN") || package.contains("QFPN")
}

/// The square body of a QFN chip. Its pins mix their colour with the grey body while signal names and user labels
/// sit as text outside the square, so we keep rows and columns with a long unbroken run of non-white pixels.
fn qfn_box(img: &Picture, [x0, y0, x1, y1]: [i32; 4]) -> Option<[i32; 4]> {
    let ink = |x, y| img.at(x, y).iter().any(|c| *c < 235);
    let row_run = |y| {
        let (mut best, mut cur) = (0, 0);
        for x in x0..x1 {
            cur = if ink(x, y) { cur + 1 } else { 0 };
            best = best.max(cur);
        }
        best
    };
    let col_run = |x| {
        let (mut best, mut cur) = (0, 0);
        for y in y0..y1 {
            cur = if ink(x, y) { cur + 1 } else { 0 };
            best = best.max(cur);
        }
        best
    };
    let rows: Vec<i32> = (y0..y1).map(row_run).collect();
    let cols: Vec<i32> = (x0..x1).map(col_run).collect();
    let (mr, mc) = (rows.iter().copied().max().unwrap_or(0), cols.iter().copied().max().unwrap_or(0));
    if mr < 8 || mc < 8 {
        return None;
    }
    let (rt, ct) = ((mr / 2).max(8), (mc / 2).max(8));
    let (t, b) = (rows.iter().position(|r| *r >= rt)? as i32 + y0, rows.iter().rposition(|r| *r >= rt)? as i32 + y0 + 1);
    let (l, r) = (cols.iter().position(|c| *c >= ct)? as i32 + x0, cols.iter().rposition(|c| *c >= ct)? as i32 + x0 + 1);
    Some([l, t, r, b])
}

/// Row and column of a ball: `B12`.
fn ball(place: &str) -> Option<((usize, &str), f64)> {
    let at = place.find(|c: char| c.is_ascii_digit()).filter(|i| *i > 0)?;
    Some(((at, &place[..at]), place[at..].parse().ok()?))
}

/// The first row that has so many new pixels side by side, returning its full changed horizontal span `[lx..rx)` across
/// the top 3 rows (border + title bar) and its `y`.
fn new_row(before: &Picture, now: &Picture, [x0, y0, x1, y1]: [i32; 4], run: i32) -> Option<(i32, i32, i32)> {
    (y0..y1).find_map(|y| {
        let mut long = 0;
        let hit = (x0..x1).find(|x| {
            long = if before.at(*x, y) == now.at(*x, y) { 0 } else { long + 1 };
            long >= run
        })?;
        let changed = |x| (y..(y + 3).min(y1)).any(|yy| before.at(x, yy) != now.at(x, yy));
        let mut lx = hit;
        while lx > x0 && changed(lx - 1) {
            lx -= 1;
        }
        let mut rx = hit + 1;
        while rx < x1 && changed(rx) {
            rx += 1;
        }
        Some((lx, rx, y))
    })
}

/// Green or yellow, also when it is mixed with the grey of the chip.
fn in_use(colour: [u8; 3]) -> bool {
    let [r, g, b] = colour.map(i32::from);
    g - r.max(b) >= 15 || r.min(g) - b >= 50
}

/// Where a pin is drawn, from its place on the package and the box of the drawing.
fn pin_place(chip: &Chip, place: &str, [l, t, r, b]: [f64; 4]) -> R<Rect> {
    let around = |x: f64, y: f64, width: f64, height: f64| Rect { x: (x - width / 2.0) as i32, y: (y - height / 2.0) as i32, width: width as i32, height: height as i32 };
    if let Some((row, column)) = ball(place) {
        let all: Vec<_> = chip.pins.iter().filter_map(|(_, p, _)| ball(p)).collect();
        let rows: BTreeSet<_> = all.iter().map(|(row, _)| row).collect();
        let columns = all.iter().map(|(_, c)| *c).fold(1.0, f64::max);
        // the edge is a twelfth of the way from one ball to the next
        let (dx, dy) = ((r - l) / (columns + 1.0 / 6.0), (b - t) / (rows.len() as f64 + 1.0 / 6.0));
        let above = rows.iter().take_while(|r| ***r < row).count() as f64;
        return Ok(around(l + dx * (column - 1.0 + 7.0 / 12.0), t + dy * (above + 7.0 / 12.0), dx * 0.6, dy * 0.6));
    }
    if let (Some(legs), Ok(pos)) = (re!(r"^(?:TS)?SOP?(\d+)").captures(&chip.package), place.parse::<f64>()) {
        let side = legs[1].parse::<f64>().unwrap_or(2.0) / 2.0;
        let (wide, high) = ((r - l) * 0.1, (b - t) / side);
        let (x, row) = if pos <= side { (l + wide * 0.7, pos) } else { (r - wide * 0.7, 2.0 * side + 1.0 - pos) };
        return Ok(around(x, t + (row - 0.5) * high, wide, high * 0.6));
    }
    let (Some((side, pitch)), Ok(pos)) = (pin_pitch(chip, [l, t, r, b]), place.parse::<i32>()) else { return fail(format!("Pins of a {} package cannot be clicked by position.", chip.package)) };
    let depth = 1.75 * pitch;
    let along = depth + (((pos - 1) % side) as f64 + 0.5) * pitch;
    let (x, y) = match (pos - 1) / side {
        0 => (l + depth / 2.0, t + along),
        1 => (l + along, b - depth / 2.0),
        2 => (r - depth / 2.0, b - along),
        _ => (r - along, t + depth / 2.0),
    };
    // without its black edges
    let (long, short) = ((depth * 0.7) as i32, (pitch * 0.6) as i32);
    let (width, height) = if (pos - 1) / side % 2 == 0 { (long, short) } else { (short, long) };
    Ok(Rect { x: x.round() as i32 - width / 2, y: y.round() as i32 - height / 2, width, height })
}

/// Where a row of a pin's list is when only `view` pixels of the list fit in its box: steps of the wheel to it, then its
/// place below the title bar. One step moves the list by 30 pixels, until its end.
fn list_row(index: i32, count: i32, view: i32) -> (i32, i32) {
    let ticks = ((18 * (index + 1) - view).max(0) + 29) / 30;
    (ticks, 18 * index + 9 - (30 * ticks).min((18 * count - view).max(0)))
}

/// The whole path. Git Bash and WSL write `C:/work` as `/c/work` and `/mnt/c/work`.
fn full(path: &str) -> String {
    let mut path = path.trim().trim_matches(['"', '\'']).to_string();
    if let Some(m) = re!(r"^(?:/mnt)?/([A-Za-z])(/.*)$").captures(&path).filter(|_| cfg!(windows)) {
        path = format!("{}:{}", m[1].to_uppercase(), &m[2]);
    }
    if let Some(rest) = path.strip_prefix("~/").or(path.strip_prefix("~\\")) {
        path = crate::setup::home().join(rest).to_string_lossy().into();
    }
    std::path::absolute(&path).map_or(path.clone(), |p| p.to_string_lossy().replace('\\', "/"))
}

/// Seen once in 41 U5 projects: CubeMX saves the names of clock values instead of the values
/// (`RCC.OscillatorType=OscillatorTypeHSI`, `RCC.ClockTypeARG=ClockType`) and then writes C code with those names,
/// which cannot be compiled. A good file has none of these lines, and CubeMX works them out again when it opens it.
fn without_spoiled_clock(ioc: &str) -> Option<String> {
    let bad = |key: &str, val: &str| key.strip_suffix("ARG").is_some_and(|k| k == val) || ["ClockType", "OscillatorType"].contains(&key) && val.starts_with(key);
    let gone: Vec<&str> = ioc.lines().filter_map(|l| l.strip_prefix("RCC.")?.split_once('=')).filter(|(k, v)| bad(k, v.trim())).map(|(k, _)| k).collect();
    if gone.is_empty() {
        return None;
    }
    let keep = |l: &str| l.strip_prefix("RCC.").and_then(|l| l.split_once('=')).is_none_or(|(k, _)| !gone.contains(&k));
    let fix = |l: &str| match l.strip_prefix("RCC.IPParameters=") {
        Some(list) => format!("RCC.IPParameters={}", list.split(',').filter(|p| !gone.contains(&p.trim())).collect::<Vec<_>>().join(",")),
        None => l.into(),
    };
    Some(ioc.lines().filter(|l| keep(l)).map(fix).collect::<Vec<_>>().join("\n") + "\n")
}

/// Match a `clock <key>=<source>` key against the mux labels on CubeMX's Clock Configuration page,
/// e.g. `lptim1` -> `LPTIM1 Clock Mux`, `lptim3` -> `LPTIM3,4 Clock Mux`, `adc` -> `ADC,DAC Clock Mux`, `dac` -> `DAC Clock Mux`.
fn match_clock_mux(labels: &[&str], key: &str) -> Result<String, String> {
    fn canon(s: &str) -> &str {
        if s == "ck48" { "clk48" } else { s }
    }
    let k = canon(&norm(key)).to_string();
    let head = |l: &str| -> String {
        let low = l.trim();
        for suf in [" Clock Mux", " Source Mux", " Mux", " clock mux", " source mux", " mux"] {
            if let Some(h) = low.strip_suffix(suf) {
                return h.trim().to_string();
            }
        }
        low.to_string()
    };
    let tokens = |h: &str| -> Vec<String> {
        let mut out = vec![];
        let mut prefix = String::new();
        for part in h.split([',', '/']).map(str::trim).filter(|p| !p.is_empty()) {
            let n = norm(part);
            if n.bytes().all(|b| b.is_ascii_digit()) && !prefix.is_empty() {
                out.push(format!("{prefix}{n}"));
            } else {
                prefix = n.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
                out.push(canon(&n).to_string());
            }
        }
        out
    };
    let mut exact: Vec<&str> = labels.iter().copied().filter(|l| canon(&norm(&head(l))) == k || norm(l) == k).collect();
    exact.sort_unstable();
    exact.dedup();
    if exact.len() == 1 {
        return Ok(exact[0].into());
    }
    let mut by_tok: Vec<&str> = labels.iter().copied().filter(|l| tokens(&head(l)).iter().any(|t| t == &k)).collect();
    by_tok.sort_unstable();
    by_tok.dedup();
    if by_tok.len() == 1 {
        return Ok(by_tok[0].into());
    }
    if by_tok.is_empty() {
        let mut loose: Vec<&str> = labels
            .iter()
            .copied()
            .filter(|l| tokens(&head(l)).iter().any(|t| t.strip_suffix('1') == Some(k.as_str()) || k.strip_suffix('1') == Some(t.as_str())))
            .collect();
        loose.sort_unstable();
        loose.dedup();
        if loose.len() == 1 {
            return Ok(loose[0].into());
        }
        if !loose.is_empty() {
            return Err(format!("Clock option {} matches several muxes: {}.", q(key), list(&loose)));
        }
    } else {
        return Err(format!("Clock option {} matches several muxes: {}.", q(key), list(&by_tok)));
    }
    let mut offer: Vec<&str> = labels.iter().copied().filter(|l| !["System Clock Mux", "PLL Source Mux", "PLL1 Source Mux"].contains(l)).collect();
    offer.sort_unstable();
    offer.dedup();
    Err(format!("Unknown clock option {}. Use hclk, sysclk, hse, lse, pll, source, rtc, or a peripheral mux on screen: {}", q(key), list(&offer)))
}

fn same_file(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && if cfg!(windows) { full(a).eq_ignore_ascii_case(&full(b)) } else { full(a) == full(b) }
}

#[cfg(test)]
mod tests;
