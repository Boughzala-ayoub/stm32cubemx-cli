//! What the program learns by itself.
//!
//! Rules are used on the next plan without asking. There are two kinds, both only from something that failed and
//! then worked in a project that was saved: `late` (the setting works after the rest of the plan) and `write`
//! (the name or choice was unclear, and the next wording was accepted). A rule that fails is dropped.
//! Lessons are known traps with their fix. They are shown when they fit, for the AI to read.

use crate::{
    setup::folder,
    text::{Ioc, Step, q, words},
};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path, time::SystemTime};

const RULES: &str = include_str!("rules.json");
const LESSONS: &str = include_str!("lessons.json");

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    #[serde(rename = "do")]
    pub act: String,
    pub ip: String,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_value: Option<String>,
    pub family: String,
    pub cubemx: String,
    pub confirmed: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
}

/// An option of a plan line that a rule has changed, and how it was written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Learned {
    pub key: String,
    pub val: String,
    pub was_key: String,
    pub was_val: String,
    pub rule: Rule,
}

fn flat(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ">.+/-".contains(*c)).collect()
}

/// What holds for TIM4 holds for TIM3; if not, the rule is dropped.
fn kind_of(ip: &str) -> String {
    ip.to_uppercase().trim_end_matches(|c: char| c.is_ascii_digit()).into()
}

type Id = (String, String, String, String, String);

impl Rule {
    fn id(&self) -> Id {
        (self.act.clone(), self.family.clone(), self.ip.clone(), flat(&self.key), flat(self.value.as_deref().unwrap_or("")))
    }

    fn say(&self) -> String {
        let at = format!("{} {}: ", if self.family.is_empty() { "any chip" } else { &self.family }, self.ip);
        let or = |o: &Option<String>| q(o.as_deref().unwrap_or(""));
        match (self.act.as_str(), &self.value) {
            ("late", _) => format!("{at}set {} after the rest of the plan", q(&self.key)),
            (_, Some(_)) => format!("{at}for {} write {} instead of {}", q(&self.key), or(&self.as_value), or(&self.value)),
            _ => format!("{at}write {} instead of {}", or(&self.as_key), q(&self.key)),
        }
    }
}

/// Write a file so that a stop in the middle leaves the old one.
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let part = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&part, text)?;
    fs::rename(&part, path)
}

fn own_rules() -> Vec<Rule> {
    let raw = fs::read_to_string(folder().join("rules.json")).unwrap_or_default();
    let rows: Vec<Rule> = serde_json::from_str(&raw).unwrap_or_default(); // a damaged file must not stop the program
    rows.into_iter().filter(|r| ["late", "write"].contains(&r.act.as_str()) && !r.ip.is_empty() && !r.key.is_empty() && !elsewhere(&r.key, r.as_key.as_deref())).collect()
}

/// 'Rank 2 > Sampling Time' for 'Sampling Time' is a choice for one project, and the other way round something is lost:
/// no wording for every project (0.2.0 has learned such rules).
fn elsewhere(key: &str, as_key: Option<&str>) -> bool {
    as_key.is_some_and(|new| new.matches('>').count() != key.matches('>').count())
}

fn store(rows: &[Rule]) {
    let rows = &rows[rows.len().saturating_sub(300)..];
    let _ = write_whole(&folder().join("rules.json"), &serde_json::to_string_pretty(rows).unwrap_or_default());
}

/// Shipped rules, then the learned ones; a learned one replaces the shipped one it is about.
pub fn rules() -> Vec<Rule> {
    let shipped: Vec<Rule> = serde_json::from_str(RULES).unwrap_or_default();
    let mut all: BTreeMap<Id, Rule> = BTreeMap::new();
    all.extend(shipped.into_iter().chain(own_rules()).map(|r| (r.id(), r)));
    all.into_values().filter(|r| r.off.is_none()).collect()
}

/// The plan with everything learned so far worked in.
pub fn apply(steps: Vec<Step>, chip: &str, known: &[Rule]) -> Vec<Step> {
    let chip = chip.to_uppercase();
    let find = |act: &str, ip: &str, key: &str, val: Option<&str>| {
        known.iter().find(|r| chip.starts_with(&r.family) && r.act == act && r.ip == ip && flat(&r.key) == flat(key) && r.value.as_deref().map(flat) == val.map(flat))
    };
    let mut out: Vec<Step> = vec![];
    for step in steps {
        if step.kind != "set" {
            out.push(step);
            continue;
        }
        let ip = kind_of(&step.target);
        let (mut now, mut late, mut learned) = (vec![], vec![], vec![]);
        for (key, val) in &step.opts {
            let (mut to, mut rule) = ((key.clone(), val.clone()), None);
            if let Some(r) = find("write", &ip, key, None) {
                (to.0, rule) = (r.as_key.clone().unwrap_or_else(|| key.clone()), Some(r));
            }
            if let Some(r) = find("write", &ip, key, Some(val)) {
                (to.1, rule) = (r.as_value.clone().unwrap_or_else(|| val.clone()), Some(r));
            }
            let last = find("late", &ip, key, None).or_else(|| find("late", &ip, &to.0, None));
            if let Some(r) = rule.or(last) {
                learned.push(Learned { key: to.0.clone(), val: to.1.clone(), was_key: key.clone(), was_val: val.clone(), rule: r.clone() });
            }
            if last.is_some() { late.push(to) } else { now.push(to) }
        }
        if !now.is_empty() || late.is_empty() {
            out.push(Step { opts: now, learned: learned.clone(), ..step.clone() });
        }
        if !late.is_empty() {
            let line = format!("{}: {}", step.target, late.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; "));
            out.push(Step { opts: late, learned, line, rank: 6.2, ..step }); // after dma and the clock: a high baud rate needs the final clock
        }
    }
    out.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    out
}

/// What "this failed, then that worked" teaches.
#[derive(Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // lives for one line
pub enum Taught {
    Nothing,
    SameLine,
    Rule(Rule),
}

pub fn reworded(redo: &Step, why: &str, target: &str, key: &str, val: &str) -> Taught {
    if redo.kind != "set" || !redo.target.eq_ignore_ascii_case(target) || redo.opts.len() != 1 {
        return Taught::Nothing;
    }
    let (old_key, old_val) = &redo.opts[0];
    let (same_key, same_val) = (flat(old_key) == flat(key), flat(old_val) == flat(val));
    let part = |a: &str, b: &str| {
        let (a, b) = (words(a), words(b));
        !a.is_empty() && (a.is_subset(&b) || b.is_subset(&a))
    };
    let rule = Rule { act: "write".into(), ip: kind_of(target), key: old_key.clone(), ..Default::default() };
    if same_key && same_val {
        Taught::SameLine
    } else if same_val && crate::re!(r"has no setting|not one clear section").is_match(why) && part(old_key, key) && !elsewhere(old_key, Some(key)) {
        Taught::Rule(Rule { as_key: Some(key.into()), ..rule })
    } else if same_key && why.contains("not one clear choice") && part(old_val, val) {
        Taught::Rule(Rule { value: Some(old_val.clone()), as_value: Some(val.into()), ..rule })
    } else {
        Taught::Nothing
    }
}

pub fn late(target: &str, key: &str) -> Rule {
    Rule { act: "late".into(), ip: kind_of(target), key: key.into(), ..Default::default() }
}

/// Store what the finished project proved; says in words what is new.
pub fn keep(new: &[Rule], ioc: &Ioc) -> Vec<String> {
    let (mut rows, mut said) = (own_rules(), vec![]);
    let before = rows.clone();
    for rule in new {
        let mut rule = Rule { family: ioc.text("Mcu.Family").into(), cubemx: ioc.text("MxCube.Version").into(), confirmed: today(), ..rule.clone() };
        let long = |t: &Option<String>| t.as_ref().is_some_and(|t| t.len() > 160);
        if rule.family.is_empty() || rule.key.len() > 160 || long(&rule.as_key) || long(&rule.value) || long(&rule.as_value) {
            continue;
        }
        let old = rows.iter().find(|r| r.id() == rule.id()).cloned().or_else(|| rules().into_iter().find(|r| r.id() == rule.id()));
        match old {
            Some(o) if o.off.is_some() || (&o.as_key, &o.as_value) == (&rule.as_key, &rule.as_value) => continue,
            Some(_) => rule.off = Some("two different corrections were seen, so the wording stays a question".into()),
            None => said.push(rule.say()),
        }
        rows.retain(|r| r.id() != rule.id());
        rows.push(rule);
    }
    if rows != before {
        store(&rows);
    }
    said
}

pub fn drop_rule(rule: &Rule) {
    let mut rows = own_rules();
    rows.retain(|r| r.id() != rule.id());
    rows.push(Rule { off: Some("it failed when it was used".into()), ..rule.clone() });
    store(&rows);
}

/// One line for each saved project, to see whether the program gets better.
pub fn log(run: &Value) {
    let _ = fs::create_dir_all(folder());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(folder().join("runs.jsonl")) {
        let _ = writeln!(f, "{run}");
    }
}

pub fn runs() -> Vec<Value> {
    let raw = fs::read_to_string(folder().join("runs.jsonl")).unwrap_or_default();
    raw.lines().filter_map(|l| serde_json::from_str(l).ok()).filter(|r: &Value| r["failed"].is_array()).collect()
}

/// The rules in use, the last runs, and what no rule solves.
pub fn report() -> Value {
    let past = runs();
    let last: Vec<String> = past.iter().rev().take(10).map(|r| format!("{} {}: {} of {} steps failed at first, {} s", r["date"].as_str().unwrap_or(""), r["chip"].as_str().unwrap_or(""), r["failed"].as_array().map_or(0, Vec::len), r["steps"], r["seconds"])).collect();
    let mut often: BTreeMap<String, usize> = BTreeMap::new();
    for f in past.iter().flat_map(|r| r["failed"].as_array().into_iter().flatten()).filter(|f| f["solved"].as_str().unwrap_or("").is_empty()) {
        *often.entry(f["step"].as_str().unwrap_or("").into()).or_default() += 1;
    }
    let mut often: Vec<(String, usize)> = often.into_iter().collect();
    often.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    json!({"rules": rules().iter().map(Rule::say).collect::<Vec<_>>(), "last_projects": last, "never_solved": often.iter().take(10).map(|(s, n)| format!("{n}x {s}")).collect::<Vec<_>>()})
}

// ---- dates without a library ------------------------------------------------------------------------------

/// `2026-12-23T01:52:09Z`
pub fn now_utc() -> String {
    let s = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (s.div_euclid(86400), s.rem_euclid(86400));
    // Howard Hinnant, "chrono-compatible low-level date algorithms", civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

fn today() -> String {
    now_utc()[..10].into()
}

// ---- lessons ------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lesson {
    pub when: String,
    pub family: String,
    pub trap: String,
    pub fix: String,
    pub evidence: String,
    pub cubemx: String,
    pub confirmed: String,
}

fn pattern(text: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(text).case_insensitive(true).build()
}

impl Lesson {
    pub fn brief(&self) -> String {
        format!("{} -> {} (seen on {}, CubeMX {})", self.trap, self.fix, if self.family.is_empty() { "any chip" } else { &self.family }, self.cubemx)
    }
    fn good(&self) -> bool {
        ![&self.when, &self.trap, &self.fix].iter().any(|f| f.trim().is_empty()) && pattern(&self.when).is_ok()
    }
}

fn own_lessons() -> Vec<Lesson> {
    serde_json::from_str(&fs::read_to_string(folder().join("lessons.json")).unwrap_or_default()).unwrap_or_default()
}

pub fn lessons() -> Vec<Lesson> {
    let shipped: Vec<Lesson> = serde_json::from_str(LESSONS).unwrap_or_default();
    shipped.into_iter().chain(own_lessons()).filter(Lesson::good).collect()
}

/// Lessons whose situation is in the text; those of another chip family are left out.
pub fn traps(text: &str, chip: &str) -> Vec<Lesson> {
    let fits = |p: &str, t: &str| pattern(p).is_ok_and(|r| r.is_match(t));
    lessons().into_iter().filter(|l| fits(&l.when, text) && (chip.is_empty() || l.family.is_empty() || fits(&l.family, chip))).collect()
}

/// Save a lesson of the AI, if the trap really happened and the saved file proves the fix.
pub fn learn(step: &Step, failures: &[String], ioc: &Ioc) -> Result<(), String> {
    let of = |k: &str| step.opt(k).unwrap_or("").trim().to_string();
    let (when, trap, fix, proof) = (of("when"), of("trap"), of("fix"), of("proof"));
    let missing: Vec<&str> = [("when", &when), ("trap", &trap), ("fix", &fix), ("proof", &proof)].iter().filter(|(_, v)| v.is_empty()).map(|(k, _)| *k).collect();
    if !missing.is_empty() {
        return Err(format!("A lesson needs when, trap, fix and proof; missing: {}.", missing.join(", ")));
    }
    if [&when, &trap, &fix].iter().any(|t| t.len() > 400) {
        return Err("Keep each part of a lesson under 400 characters.".into());
    }
    let find = pattern(&when).map_err(|e| format!("'when' is not a valid search pattern: {e}"))?;
    let Some(seen) = failures.iter().rev().find(|f| find.is_match(f)) else { return Err(format!("Not saved: nothing that failed in this session matches when={}.", q(&when))) };
    let (key, want) = proof.split_once('=').map_or((proof.as_str(), ""), |(k, v)| (k.trim(), v.trim()));
    if want.is_empty() || ioc.get(key).map(str::trim) != Some(want) {
        return Err(format!("Not saved: the saved .ioc has {key}={}, not {}.", ioc.get(key).map_or("nothing".into(), q), q(want)));
    }
    if lessons().iter().any(|l| l.when == when && l.fix == fix) {
        return Err("This lesson is already known.".into());
    }
    let evidence = format!("{proof} in a saved project; the program saw: {}", seen.chars().take(160).collect::<String>());
    let mut rows = own_lessons();
    rows.push(Lesson { when, trap, fix, evidence, family: ioc.text("Mcu.Family").into(), cubemx: ioc.text("MxCube.Version").into(), confirmed: today() });
    write_whole(&folder().join("lessons.json"), &serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{session::tests::own_folder, text::parse_plan};

    fn props(text: &str) -> Ioc {
        Ioc::parse(text)
    }

    #[test]
    fn every_shipped_lesson_and_rule_can_be_used() {
        let raw: Vec<Lesson> = serde_json::from_str(LESSONS).unwrap();
        assert!(raw.len() >= 15 && raw.iter().all(|l| l.good() && pattern(&l.family).is_ok() && !l.cubemx.is_empty() && !l.evidence.is_empty()));
        assert!(!serde_json::from_str::<Vec<Rule>>(RULES).unwrap().is_empty());
        let pink = "check values: CubeMX marks a value as wrong (pink cross): LPUART1: Baud Rate = 9600 Bits/s.";
        let _own = own_folder();
        assert!(traps(pink, "STM32U575ZITxQ")[0].fix.contains("ClockPrescaler"));
        assert!(!traps(pink, "STM32F446RETx").iter().any(|l| l.fix.contains("ClockPrescaler")));
    }

    #[test]
    fn a_new_lesson_needs_a_seen_trap_and_a_proof() {
        let _own = own_folder();
        let ioc = props("SPI9.Mode=MASTER\nMcu.Family=STM32F4\nMxCube.Version=6.18.0\n");
        let line = |proof: &str| parse_plan(&format!("lesson when=SPI9.*greyed; trap=SPI9 is greyed out; fix=free PZ1 first; proof={proof}")).unwrap().remove(0);
        let failed = ["SPI9: Mode=Master: 'Mode' is greyed out".to_string()];
        assert!(learn(&line("SPI9.Mode=MASTER"), &[], &ioc).unwrap_err().contains("nothing that failed"));
        assert!(learn(&line("SPI9.Mode=SLAVE"), &failed, &ioc).unwrap_err().contains("saved .ioc has"));
        assert!(learn(&line(""), &failed, &ioc).unwrap_err().contains("missing: proof"));
        assert!(own_lessons().is_empty());
        learn(&line("SPI9.Mode=MASTER"), &failed, &ioc).unwrap();
        assert_eq!(traps("SPI9: Mode: it is greyed out", "STM32F407VGTx").last().unwrap().fix, "free PZ1 first");
        assert!(learn(&line("SPI9.Mode=MASTER"), &failed, &ioc).unwrap_err().contains("already known"));
        fs::write(folder().join("lessons.json"), "{broken").unwrap();
        assert!(lessons().len() >= 15); // a damaged file is ignored
    }

    #[test]
    fn only_a_real_correction_becomes_a_rule() {
        let rule = |old: &str, why: &str, new: &str| {
            let (old, new) = (parse_plan(old).unwrap().remove(0), parse_plan(new).unwrap().remove(0));
            match reworded(&old, why, &new.target, &new.opts[0].0, &new.opts[0].1) {
                Taught::Rule(r) => r.as_key.or(r.as_value),
                _ => None,
            }
        };
        let unknown = "TIM4 has no setting 'Counter Prescaler'. Mode pane: [...]";
        assert_eq!(rule("TIM4: Prescaler Counter=0", unknown, "TIM4: Prescaler=0").as_deref(), Some("Prescaler"));
        assert_eq!(rule("TIM4: Prescaler Counter=0", unknown, "TIM4: Prescaler=7"), None); // the AI changed its mind
        assert_eq!(rule("TIM4: Prescaler Counter=0", unknown, "TIM4: Period=0"), None);
        assert_eq!(rule("TIM4: Prescaler Counter=0", unknown, "TIM3: Prescaler=0"), None);
        // one of several rows is chosen for this project, not for each one to come
        assert_eq!(rule("ADC1: Sampling Time=480", "'Sampling Time' fits several rows, one for each of [...]", "ADC1: Rank 2 > Sampling Time=480"), None);
        assert_eq!(rule("TIM4: Selection=Update", "'Selection' fits several rows: [...]", "TIM4: Trigger Event Selection TRGO2=Update"), None);
        assert_eq!(rule("ADC1: Rank 1 > Sampling Time=480 Cycles", "'Rank 1' is not one clear section: []", "ADC1: Sampling Time=480 Cycles"), None);
        assert_eq!(rule("ADC1: Edge=rising", "'rising' is not one clear choice. On offer: [...]", "ADC1: Edge=Trigger on rising edge").as_deref(), Some("Trigger on rising edge"));
        assert_eq!(rule("ADC1: Edge=rising", "it is greyed out", "ADC1: Edge=Trigger on rising edge"), None);
    }

    #[test]
    fn a_rule_is_kept_once_dropped_for_good_and_never_guesses() {
        let _own = own_folder();
        let ioc = props("Mcu.Family=STM32F4\n");
        let one = Rule { act: "write".into(), ip: "TIM".into(), key: "Ratio".into(), as_key: Some("Ratio A".into()), ..Default::default() };
        let mine = || rules().into_iter().filter(|r| r.key == "Ratio").count();
        assert_eq!((keep(std::slice::from_ref(&one), &ioc).len(), keep(std::slice::from_ref(&one), &ioc).len(), mine()), (1, 0, 1));
        keep(&[Rule { as_key: Some("Ratio B".into()), ..one.clone() }], &ioc);
        assert_eq!(mine(), 0); // two meanings were seen, so it stays a question
        let two = Rule { key: "Mode".into(), ..one };
        keep(std::slice::from_ref(&two), &ioc);
        drop_rule(&Rule { family: "STM32F4".into(), ..two.clone() });
        assert!(keep(&[two], &ioc).is_empty() && !rules().iter().any(|r| r.key == "Mode"));
        // learned by 0.2.0
        for (key, new) in [("Rank 1 > Sampling Time", "Sampling Time"), ("Sampling Time", "Rank 2 > Sampling Time")] {
            store(&[Rule { act: "write".into(), ip: "ADC".into(), key: key.into(), as_key: Some(new.into()), ..Default::default() }]);
            assert!(!rules().iter().any(|r| r.key == key));
        }
    }

    #[test]
    fn a_high_baud_rate_is_set_after_the_clock() {
        // 921600 baud is refused while a new U575 still runs from its 4 MHz start clock
        let _own = own_folder();
        let plan = parse_plan("USART1: Mode=Asynchronous; Baud Rate=921600\nclock hclk=160\nsave C:/practice/a/a.ioc").unwrap();
        let s = apply(plan, "STM32U575ZIT6Q", &rules());
        let brief: Vec<(&str, &str)> = s.iter().map(|s| (s.kind.as_str(), s.opts.first().map_or("", |o| o.0.as_str()))).collect();
        assert_eq!(brief, [("set", "Mode"), ("clock", "hclk"), ("set", "Baud Rate"), ("save", "")]);
    }

    #[test]
    fn a_date_is_a_date() {
        assert!(crate::re!(r"^20\d\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T\d\d:\d\d:\d\dZ$").is_match(&now_utc()));
    }
}
