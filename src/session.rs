//! What has to be remembered between two commands, and the questions that only the user may answer.

use crate::{
    learn::{Rule, now_utc, write_whole},
    mx::El,
    setup::folder,
    text::{Ioc, Step, is_off, q},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    hash::{Hash, Hasher},
    path::Path,
};

/// A question of CubeMX. While it is open nothing else is clicked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    pub kind: String,
    pub subject: String,
    pub question: String,
    pub evidence: String,
    pub choices: Vec<String>,
    /// What an agreed audit is stored under.
    pub keys: Vec<String>,
    /// The project it is about; empty when that is not certain.
    pub ioc: String,
    pub n: u64,
}

/// A line that failed: for a second try, and to learn from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Failed {
    pub step: String,
    pub why: String,
    pub redo: Step,
    pub tried: bool,
    /// From an earlier plan: the AI decides about it.
    pub old: bool,
    pub log: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: u64,
    pub step: String,
    pub why: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub solved: String,
}

/// Numbers of the project at work, for the log.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub steps: u32,
    pub calls: u32,
    pub seconds: f64,
    pub failed: Vec<Entry>,
}

/// Settings of the Mode pane with a twin, such as the two halves of a SAI. All of it is about the plan at work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Twins {
    /// The group that a line took which names none, and why that one. By the number of the setting and its name. Without
    /// a group all of them had the value already.
    pub took: BTreeMap<String, (String, String)>,
    /// What this pass through the plan has set. By page, group and name.
    pub set: BTreeMap<String, String>,
    /// Settings that fit several controls, by number, and what was said about them.
    pub unclear: BTreeMap<u64, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// The CubeMX this is about.
    pub token: String,
    pub ids: u64,
    /// File of the open project, as far as it is known.
    pub ioc: String,
    /// The project that was open at the last look, as the title of the window says it.
    pub title: String,
    /// Title of the window while a project started by a plan has no file yet.
    pub untitled: String,
    /// The `new` line of a project that has no file yet.
    pub begun: Option<Step>,
    /// The save path of the plan that began it.
    pub begun_for: String,
    /// The open project was made by a plan, not by the user.
    pub ours: bool,
    /// What `run continue` still has to do, and where the plan saves.
    pub rest: Option<(Vec<Step>, String)>,
    /// Every line of the plan at work, and those of earlier plans since the last save.
    pub all: Vec<Step>,
    pub seen: Vec<Step>,
    /// Peripherals set in the open project.
    pub pages: Vec<String>,
    /// Those with a mode that the plan at work has changed, in capitals.
    pub modes_set: BTreeSet<String>,
    pub twins: Twins,
    pub failed: Vec<Failed>,
    pub reopened: bool,
    pub restarts: u32,
    /// Rules that wait for the project to be saved.
    pub learned: Vec<Rule>,
    pub run: Run,
    /// What a new lesson may refer to.
    pub failures: Vec<String>,
    pub shown_traps: Vec<String>,
    pub practice: bool,
    /// Dialogs that practice mode answered; logged when the project has a file.
    pub choices: Vec<(String, String)>,
    pub pending: Option<Ask>,
    /// What the user answered during this plan: a step done again gets the same dialog again.
    pub answers: Vec<(Ask, String)>,
    /// The dialog of this step was answered, and CubeMX goes on with it by itself.
    pub under_way: bool,
    /// The code of the project is not from its last state: do not compile it.
    pub stale: bool,
    /// What failed (step, why) in a plan that `run continue` goes on with.
    pub bad: Vec<(String, String)>,
    /// Pin lines that ST's files rule out. Sent once more they are tried.
    pub refused: Vec<String>,
    pub elements: Vec<El>,
    /// States of project files that need no copy: one is made, or we wrote it. The path and the time of the file.
    pub safe: Vec<(String, u64)>,
}

impl Session {
    pub fn load() -> Session {
        serde_json::from_str(&fs::read_to_string(folder().join("session.json")).unwrap_or_default()).unwrap_or_default()
    }

    /// After every step: a command that is stopped from outside can be continued.
    pub fn save(&self) {
        let _ = write_whole(&folder().join("session.json"), &serde_json::to_string(self).unwrap_or_default());
    }

    pub fn id(&mut self) -> u64 {
        self.ids += 1;
        self.ids
    }
}

impl Ask {
    /// Tells this question from the one that comes after it.
    pub fn id(&self) -> String {
        let mut h = std::hash::DefaultHasher::new();
        (self.n, &self.ioc, &self.kind, &self.subject, &self.question, &self.evidence, &self.choices).hash(&mut h);
        format!("{:08x}", h.finish() as u32)
    }

    pub fn show(&self) -> Value {
        json!({
            "status": "needs_user_decision", "question": self.question, "evidence": self.evidence, "choices": self.choices, "question_id": self.id(),
            "next": format!("Nothing more is clicked until this is answered. Show the user the question, the evidence and the choices, and wait for the reply. Then: stm32mx answer \"<choice>\" --question {} --words \"<what the user wrote>\". The user may also click the answer in the CubeMX window; then: stm32mx run continue", self.id()),
        })
    }
}

/// True only for `.../practice/.../x.ioc`.
pub fn in_practice_folder(ioc: &str) -> bool {
    let full = std::path::absolute(ioc).unwrap_or_default();
    !ioc.is_empty() && full.parent().is_some_and(|p| p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("practice")))
}

/// Practice mode never answers these: they touch the computer, the ST account or other files, not the
/// throwaway project.
pub fn must_ask_user(text: &str) -> bool {
    crate::re!(r"(?i)firmware|package|download|install|licen[cs]|sign.?in|log.?in|password|account|update|upgrade|migrat|overwrit|already exist|delete|replace").is_match(text)
}

/// The button the AI may press by itself in a practice project; empty when the user has to be asked.
pub fn practice_answer(on: bool, text: &str, buttons: &[String], ioc: &str) -> String {
    if !on || !in_practice_folder(ioc) || must_ask_user(text) {
        return String::new();
    }
    let low = text.to_lowercase();
    let known = [
        ("has been modified would you like to save", "Yes"),
        ("such default configuration", "No"),   // nothing the job did not ask for
        ("automatic clock issues solver", "No"), // it moves dividers and sources without a word
        ("clock wizard", "Cancel"),
        ("no solution found", "Cancel"),
        ("preemption priorities have been set to 5 according to freertos", "OK"), // it only tells
    ];
    let answer = known.iter().find(|(p, _)| low.contains(p)).map_or("", |(_, a)| a);
    buttons.iter().find(|b| b.trim().eq_ignore_ascii_case(answer)).cloned().unwrap_or_default()
}

fn ledger(ioc: &str) -> std::path::PathBuf {
    Path::new(ioc).with_file_name(".stm32cubemx_decisions.json")
}

fn decisions(ioc: &str) -> Vec<Value> {
    let raw = fs::read_to_string(ledger(ioc)).unwrap_or_default();
    let v: Value = serde_json::from_str(&raw).unwrap_or_default();
    v["decisions"].as_array().cloned().unwrap_or_default()
}

/// Write a decision beside the project. `source` is `relayed` (the user's words) or `ai_practice`, never mixed up.
pub fn record(ioc: &str, key: &str, subject: &str, chosen: &str, source: &str, words: &str) {
    if ioc.is_empty() || !Path::new(ioc).is_file() {
        return;
    }
    let mut all = decisions(ioc);
    all.retain(|d| d["binding_key"] != key);
    all.push(json!({"decision_id": format!("d{}", all.len() + 1), "subject": subject, "binding_key": key, "status": "resolved", "chosen": chosen, "source": source, "user_words": words, "resolved_at": now_utc()}));
    let _ = write_whole(&ledger(ioc), &serde_json::to_string_pretty(&json!({"version": 1, "updated_at": now_utc(), "decisions": all})).unwrap_or_default());
}

/// Settings that CubeMX leaves at a doubtful default without a word: (key, what, why). Agreed ones are left out.
pub fn audit(ioc_path: &str, ioc: &Ioc) -> Vec<(String, String, String)> {
    let cpn = Some(ioc.text("Mcu.CPN")).filter(|c| !c.is_empty()).unwrap_or(ioc.text("Mcu.Name")).to_uppercase();
    let family = ioc.text("Mcu.Family").to_uppercase();
    let low: Vec<(String, String)> = ioc.0.iter().map(|(k, v)| (k.to_lowercase(), v.to_lowercase())).collect();
    let mut out: Vec<(String, String, String)> = vec![];
    let mut add = |key: String, what: &str, why: String| out.push((format!("pre_gen::{key}"), what.into(), why));

    let supply = |k: &str| ["supply", "smps", "regulator", "powermode"].iter().any(|w| k.contains(w)) || k.starts_with("pwr.");
    if cpn.ends_with('Q') && ["U5", "H5", "H7", "L5"].iter().any(|f| family.contains(f)) && !low.iter().any(|(k, v)| supply(k) && (v.contains("smps") || v.contains("ldo"))) {
        add(format!("supply::{cpn}"), "SMPS or LDO is not chosen", format!("{cpn} has a built-in SMPS (the Q at the end), but no power regulator is set, so it runs from the LDO."));
    }
    let context = ioc.text("Mcu.ContextProject").to_lowercase();
    if context.contains("trustzone") && !context.contains("disabled") && !low.iter().any(|(k, v)| k.starts_with("sau.") && !v.is_empty() && !is_off(v)) {
        add(format!("sau::{cpn}"), "TrustZone without SAU regions", "TrustZone is on, but no SAU region is set in CubeMX, so the defaults of partition_stm32*.h are used.".into());
    }
    if !low.iter().any(|(k, v)| k.ends_with(".signal") && ["swdio", "swclk", "jtag", "jtms"].iter().any(|w| v.contains(w))) {
        add(format!("debug::{cpn}"), "No debug pins", "Neither SWDIO/SWCLK nor JTAG pins are assigned. Code without them can lock the debugger out.".into());
    }
    let rtos = low.iter().any(|(k, v)| k.starts_with("mcu.ip") && ["freertos", "threadx", "azure"].iter().any(|r| v.contains(r)));
    let base: Vec<&String> = low.iter().filter(|(k, _)| k.contains("timebase")).map(|(_, v)| v).collect();
    if rtos && (base.is_empty() || base.iter().any(|v| v.contains("systick"))) {
        add(format!("rtos_timebase::{cpn}"), "RTOS with SysTick as HAL timebase", "ST recommends a hardware timer (TIM6 or TIM7) as SYS Timebase Source with an RTOS.".into());
    }
    let agreed = decisions(ioc_path);
    out.retain(|(key, _, _)| !agreed.iter().any(|d| d["binding_key"] == key.as_str()));
    out
}

/// Take the user's answer. `Err` says what is missing. `about` is the id of the question that the user has seen.
pub fn check_answer(s: &Session, choice: &str, words: &str, about: &str) -> Result<(Ask, String, &'static str), String> {
    let ask = s.pending.clone().ok_or("There is no open question.")?;
    if about.is_empty() {
        return Err(format!("Say which question it answers. The open one is {}: {} Then: stm32mx answer \"<choice>\" --question {} --words \"<what the user wrote>\"", q(&ask.subject), ask.question, ask.id()));
    }
    if about != ask.id() {
        return Err(format!("That answer is for another question. The open one is now {}: {} Show it to the user: stm32mx status", q(&ask.subject), ask.question));
    }
    let chosen = ask.choices.iter().find(|c| c.trim().eq_ignore_ascii_case(choice.trim())).cloned();
    let chosen = chosen.ok_or(format!("{} is not one of the choices: {}", q(choice), crate::text::list(&ask.choices)))?;
    let mine = s.practice && ask.kind == "dialog" && in_practice_folder(&ask.ioc) && !must_ask_user(&format!("{} | {}", ask.subject, ask.evidence));
    if words.trim().is_empty() && !mine {
        return Err("This is for the user to decide. Ask them, then add --words \"<what they wrote>\".".into());
    }
    Ok((ask, chosen, if words.trim().is_empty() { "ai_practice" } else { "relayed" }))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::{Mutex, MutexGuard},
    };

    static ONE: Mutex<u32> = Mutex::new(0);

    /// A data folder for one test: what the tests teach must not reach the rules of this computer.
    pub struct Own(pub PathBuf, #[allow(dead_code)] MutexGuard<'static, u32>);

    pub fn own_folder() -> Own {
        let mut n = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        let dir = std::env::temp_dir().join(format!("stm32mx-test-{}-{}", std::process::id(), *n));
        fs::create_dir_all(&dir).unwrap();
        // SAFETY: the lock is held, and every test that reads the variable takes it
        unsafe { std::env::set_var("STM32MX_DATA", &dir) };
        Own(dir, n)
    }

    impl Drop for Own {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn practice_mode_is_off_and_stays_in_the_practice_folder() {
        let (inside, outside) = ("C:/x/practice/a/a.ioc", "C:/x/work/practice.ioc");
        assert!(in_practice_folder(inside) && !in_practice_folder(outside) && !in_practice_folder(""));
        let yes_no = ["Yes".to_string(), "No".into()];
        let mpu = "Memory Protection Unit for Cortex-M7 | apply now such default configuration ?";
        assert_eq!(practice_answer(false, mpu, &yes_no, inside), "");
        assert_eq!(practice_answer(true, mpu, &yes_no, inside), "No");
        assert_eq!(practice_answer(true, mpu, &yes_no, outside), "");
        assert_eq!(practice_answer(true, "Question | Some new dialog", &yes_no, inside), "");
        for text in ["Download firmware package now?", "Accept the licence", "Sign in to your ST account", "Migrate the project"] {
            assert_eq!(practice_answer(true, &format!("Clock Wizard | {text}"), &["Cancel".into()], inside), "", "{text}");
        }
    }

    #[test]
    fn a_choice_of_the_ai_is_never_logged_as_the_user() {
        let own = own_folder();
        let dir = own.0.join("practice/a");
        fs::create_dir_all(&dir).unwrap();
        let ioc = dir.join("a.ioc");
        fs::write(&ioc, "").unwrap();
        let ioc = ioc.to_string_lossy().into_owned();
        let ask = Ask { kind: "dialog".into(), subject: "Clock Wizard".into(), choices: vec!["Cancel".into(), "OK".into()], ioc: ioc.clone(), ..Default::default() };
        let mut s = Session { practice: true, ioc: ioc.clone(), pending: Some(ask.clone()), ..Default::default() };
        let say = |s: &Session, choice: &str, words: &str| check_answer(s, choice, words, &s.pending.as_ref().unwrap().id());
        assert_eq!(say(&s, "cancel", "").unwrap().2, "ai_practice");
        assert_eq!(say(&s, "OK", "ok please").unwrap().2, "relayed");
        assert!(say(&s, "Maybe", "x").unwrap_err().contains("not one of the choices"));
        s.pending = Some(Ask { evidence: "Download the firmware package?".into(), ..ask.clone() });
        assert!(say(&s, "OK", "").unwrap_err().contains("for the user"));
        // to end a CubeMX that hangs, or a dialog about another project, is never for the AI
        for other in [Ask { kind: "hangs".into(), ..ask.clone() }, Ask { ioc: "C:/work/a/a.ioc".into(), ..ask.clone() }, Ask { ioc: String::new(), ..ask.clone() }] {
            s.pending = Some(other);
            assert!(say(&s, "OK", "").unwrap_err().contains("for the user"));
        }
        s = Session { practice: false, pending: Some(ask.clone()), ..s };
        let other = Ask { subject: "Another window".into(), ..ask.clone() };
        assert!(check_answer(&s, "OK", "yes", &ask.id()).is_ok() && check_answer(&s, "OK", "yes", &other.id()).unwrap_err().contains("another question"));
        assert!(say(&s, "OK", "").is_err() && check_answer(&s, "OK", "yes", "").unwrap_err().contains(&format!("--question {}", ask.id())));
        record(&ioc, "practice::x", "Clock Wizard", "Cancel", "ai_practice", "");
        let saved = fs::read_to_string(ledger(&ioc)).unwrap();
        assert!(saved.contains("ai_practice") && !saved.contains("relayed"));
    }

    #[test]
    fn doubtful_defaults_are_found_and_an_agreed_one_is_not_asked_again() {
        let own = own_folder();
        let path = own.0.join("a.ioc");
        fs::write(&path, "").unwrap();
        let path = path.to_string_lossy().into_owned();
        let bad = Ioc::parse("Mcu.CPN=STM32U575ZIT6Q\nMcu.Family=STM32U5\nMcu.ContextProject=TrustZoneEnabled\nMcu.IP0=FREERTOS\n");
        assert_eq!(audit(&path, &bad).len(), 4);
        let key = audit(&path, &bad)[0].0.clone();
        record(&path, &key, "SMPS", "proceed", "relayed", "keep it");
        assert_eq!(audit(&path, &bad).len(), 3);
        let good = Ioc::parse("Mcu.CPN=STM32U575ZIT6Q\nMcu.Family=STM32U5\nPWR.PowerMode=PWR_SMPS_SUPPLY\nPA13\\ (JTMS/SWDIO).Signal=DEBUG_JTMS-SWDIO\n");
        assert!(audit(&path, &good).is_empty(), "{:?}", audit(&path, &good));
    }

    #[test]
    fn a_session_survives_and_a_damaged_one_is_a_new_one() {
        let _own = own_folder();
        let s = Session { rest: Some((vec![Step { line: "build".into(), ..Default::default() }], "x.ioc".into())), practice: true, ..Default::default() };
        s.save();
        assert_eq!(Session::load(), s);
        fs::write(folder().join("session.json"), "{").unwrap();
        assert_eq!(Session::load(), Session::default());
    }
}
