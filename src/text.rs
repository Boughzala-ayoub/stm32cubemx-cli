//! Everything that is only text: the plan, names as CubeMX writes them, and the saved .ioc file.

use crate::learn::Learned;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::Path, sync::LazyLock};

pub const KINDS: [&str; 14] = ["practice", "new", "open", "pin", "dma", "irq", "clock", "save", "task", "queue", "toolchain", "generate", "build", "lesson"];

/// CubeMX keeps a pin that already carries the signal, so pins go before modes. The clock goes after the
/// peripherals, because it also has to fit theirs (48 MHz for USB).
pub fn order(kind: &str) -> f64 {
    match kind {
        "practice" => -1.0,
        "new" | "open" => 0.0,
        "early" => 1.0,
        "pin" => 2.0,
        "set" => 3.0,
        "task" | "queue" => 3.5,
        "dma" => 4.0,
        "irq" => 5.0,
        "clock" => 6.0,
        "toolchain" => 6.5,
        "save" => 7.0,
        "generate" => 8.0,
        "build" => 8.5,
        _ => 9.0,
    }
}

pub type Opts = Vec<(String, String)>;

/// One line of the plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// Tells two steps with the same words apart.
    pub id: u64,
    pub kind: String,
    pub line: String,
    pub target: String,
    pub opts: Opts,
    pub rank: f64,
    /// Which of the options were changed by a learned rule.
    pub learned: Vec<Learned>,
}

impl Step {
    pub fn opt(&self, key: &str) -> Option<&str> {
        self.opts.iter().rev().find(|(k, _)| norm(k) == norm(key)).map(|(_, v)| v.as_str())
    }
    /// `PA5` of `PA5=GPIO_Output`.
    pub fn name(&self) -> &str {
        self.target.split('=').next().unwrap_or("").trim()
    }
    pub fn func(&self) -> &str {
        self.target.split_once('=').map_or("", |(_, f)| f.trim())
    }
}

/// A pattern that is compiled once.
#[macro_export]
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a pattern of our own"));
        &*RE
    }};
}

pub fn norm(text: &str) -> String {
    let kept: String = text.to_lowercase().chars().filter(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || ".+-".contains(*c)).collect();
    kept.trim_matches('.').into()
}

/// A name in quotes, for the answers.
pub fn q(text: &str) -> String {
    format!("'{text}'")
}

pub fn list<S: AsRef<str>>(items: &[S]) -> String {
    format!("[{}]", items.iter().map(|i| q(i.as_ref())).collect::<Vec<_>>().join(", "))
}

pub fn is_on(text: &str) -> bool {
    ["on", "true", "1", "yes", "check", "checked", "enable", "enabled"].contains(&norm(text).as_str())
}

/// What a tick box shall be. A word that is neither on nor off must not count as off.
pub fn tick(name: &str, val: &str) -> Result<&'static str, String> {
    match (is_on(val), is_off(val)) {
        (true, _) => Ok("true"),
        (_, true) => Ok("false"),
        _ => Err(format!("{} is a tick box: use on or off, not {}.", q(name), q(val))),
    }
}

pub fn is_off(text: &str) -> bool {
    ["off", "false", "0", "no", "uncheck", "unchecked", "disable", "disabled"].contains(&norm(text).as_str())
}

fn hex_int(text: &str) -> Option<u64> {
    let h = text.trim().strip_prefix("0x").or_else(|| text.trim().strip_prefix("0X"))?;
    u64::from_str_radix(h, 16).ok()
}

/// The number at the start; None when more digits hang on it, as in `0x10`, `12ab3` or `90-1`, or hex as in `0xFF`.
fn leading_number(text: &str) -> Option<f64> {
    if re!(r"(?i)^\s*0x").is_match(text) {
        return None;
    }
    let m = re!(r"^\s*(-?\d+(?:\.\d+)?)([\w.]*(?:\s*[-+*/]\s*\d)?)").captures(text)?;
    if m[2].contains(|c: char| c.is_ascii_digit()) { None } else { m[1].parse().ok() }
}

/// `57600 Bits/s` is `57600`, `47.5 Cycles` is `47.5`, `0xFF` is `255` and `0x00FF`, `n/a` is nothing.
pub fn same_value(shown: &str, wanted: &str) -> bool {
    if norm(shown) == norm(wanted) {
        return true;
    }
    if let (Some(a), Some(b)) = (hex_int(shown).or_else(|| shown.trim().parse().ok()), hex_int(wanted).or_else(|| wanted.trim().parse().ok())) {
        return a == b;
    }
    let Some(want) = re!(r"^\s*(-?\d+(?:\.\d+)?)\s*(\S*)\s*$").captures(wanted) else { return false };
    let Some(got) = leading_number(shown) else { return false };
    want[1].parse::<f64>().is_ok_and(|w| w == got) && (want[2].is_empty() || norm(shown).contains(&norm(&want[2])))
}

pub fn words(text: &str) -> BTreeSet<String> {
    re!(r"[a-z]+|\d+").find_iter(&text.to_lowercase()).map(|m| m.as_str().to_string()).collect()
}

/// Has the option each number of the name as a whole one, and at the same word? `Channel 1` is not `Channel 12`, and
/// neither `DMA2 stream1` nor `XDMA1 stream2` is `DMA1 stream2`.
pub fn whole_numbers(option: &str, wanted: &str) -> bool {
    let parts = |t: &str| -> Vec<(String, String)> { re!(r"([a-z]*)(\d*)").captures_iter(&t.to_lowercase()).map(|m| (m[1].into(), m[2].into())).filter(|(a, n): &(String, String)| !(a.is_empty() && n.is_empty())).collect() };
    let has = parts(option);
    let free = |n: &String| has.iter().any(|(a, number)| a.is_empty() && number == n);
    parts(wanted).iter().filter(|(_, n)| !n.is_empty()).all(|(word, n)| if word.is_empty() { has.iter().any(|h| h.1 == *n) } else { has.iter().any(|h| h.0 == *word && (h.1 == *n || h.1.is_empty() && free(n))) })
}

/// The function of a pin that is meant: whole parts of a name only, as TIM1_CH1N is not TIM1_CH1. What is SYS_SWDIO and
/// ADC1_IN3 on one family is DEBUG_SWDIO and ADC1_INP3 on another.
pub fn pin_function<S: AsRef<str>>(options: &[S], wanted: &str) -> Result<usize, String> {
    let plain = |t: &str| re!(r"_INP(\d+)$").replace(&t.to_uppercase().replace("DEBUG", "SYS"), "_IN$1").into_owned();
    let parts = |t: &str| t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<BTreeSet<_>>();
    let all: Vec<String> = options.iter().map(|o| plain(o.as_ref())).collect();
    best(&all, &plain(wanted)).ok().filter(|i| parts(&plain(wanted)).is_subset(&parts(&all[*i]))).ok_or_else(|| not_clear(options, wanted))
}

fn not_clear<S: AsRef<str>>(options: &[S], wanted: &str) -> String {
    let offer: Vec<&str> = options.iter().map(|o| o.as_ref()).filter(|o| !o.is_empty()).collect();
    format!("{} is not one clear choice. On offer: {}", q(wanted), list(&offer))
}

/// The one option that is meant, or an error with everything on offer.
pub fn best<S: AsRef<str>>(options: &[S], wanted: &str) -> Result<usize, String> {
    let (w, all) = (norm(wanted), words(wanted));
    let numbers = |o: &str| whole_numbers(o, wanted);
    let tests: [&dyn Fn(&str) -> bool; 6] =
        [&|o| norm(o) == w, &|o| same_value(o, wanted), &|o| is_on(o) && is_on(wanted) || is_off(o) && is_off(wanted), &|o| norm(o).starts_with(&w) && numbers(o), &|o| norm(o).contains(&w) && numbers(o), &|o| all.is_subset(&words(o)) && numbers(o)];
    for test in tests {
        let hits: Vec<usize> = options.iter().enumerate().filter(|(_, o)| !o.as_ref().is_empty() && test(o.as_ref())).map(|(i, _)| i).collect();
        match hits.len() {
            0 => {}
            1 => return Ok(hits[0]),
            _ => {
                // 'TIM1' is the start of TIM1, TIM10 and TIM11, but a whole word of one only
                let whole: Vec<usize> = hits.into_iter().filter(|i| all.is_subset(&words(options[*i].as_ref()))).collect();
                if let [one] = whole[..] {
                    return Ok(one);
                }
                break;
            }
        }
    }
    Err(not_clear(options, wanted))
}

fn pair(text: &str) -> (String, String) {
    match text.split_once('=') {
        Some((k, v)) => (k.trim().into(), v.trim().into()),
        None => (text.trim().into(), "on".into()),
    }
}

/// The steps of a plan, in the order that avoids rework.
pub fn parse_plan(text: &str) -> Result<Vec<Step>, String> {
    let mut steps: Vec<Step> = vec![];
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // 'pin PB12: pull=up' and 'irq USART2 global interrupt: priority=5', as the answers word it
        let line = re!(r"(?i)^(pin\s+[\w/()\- ]+(?:=\s*[\w\-]+)?|(?:irq|dma)\s+(?:[^:;=\[]|\[[^\]]*\])+(?:=\s*\w+)?)\s*:").replace(line, "$1;").into_owned();
        let end = line.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(line.len());
        let (word, rest) = (line[..end].to_lowercase(), &line[end..]);
        let is_kind = KINDS.contains(&word.as_str()) && (rest.is_empty() || rest.starts_with([' ', '\t']) && !rest.trim_start().starts_with('='));
        let split = |t: &str| t.split(';').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>();
        let mut step = Step { line: line.clone(), ..Default::default() };
        if is_kind {
            let mut parts = if ["save", "open"].contains(&word.as_str()) { vec![rest.trim().trim_matches('"').to_string()] } else { split(rest) };
            if !["clock", "lesson"].contains(&word.as_str()) && !parts.is_empty() {
                step.target = parts.remove(0);
            }
            if word == "pin" {
                // PH0/OSC_IN, PC14-OSC32_IN and PA13(JTMS/SWDIO) are PH0, PC14 and PA13
                step.target = re!(r"(?i)^(P[A-Z]\d+(?:_C\b)?)[^=]*(=|$)").replace(&step.target, "$1$2").into_owned();
            }
            if word == "lesson" {
                // the fix itself may be several settings
                parts = parts.into_iter().fold(vec![], |mut all: Vec<String>, p| {
                    match all.last_mut().filter(|_| !re!(r"(?i)^(when|trap|fix|proof)\s*=").is_match(&p)) {
                        Some(last) => *last += &format!("; {p}"),
                        None => all.push(p),
                    }
                    all
                });
            }
            step.opts = parts.iter().map(|p| pair(p)).collect();
            step.kind = word;
        } else {
            let Some((head, rest)) = line.split_once(':').filter(|(h, _)| !h.trim().is_empty()) else {
                return Err(format!("Plan line not understood: {}. Use 'PERIPHERAL: name=value; name=value' or a line that starts with {}.", q(&line), KINDS.join(", ")));
            };
            (step.kind, step.target) = ("set".into(), head.trim().into());
            step.opts = split(rest).iter().map(|p| pair(p)).collect();
        }
        let early = step.kind == "set" && ["RCC", "SYS"].contains(&step.target.to_uppercase().as_str());
        step.rank = order(if early { "early" } else { &step.kind });
        // CubeMX refuses a CAN bit that is too short, also for a moment: the longer segments go before the smaller prescaler
        if step.kind == "set" && re!(r"(?i)^(FD)?CAN\d*$").is_match(&step.target) {
            let line = |target: &str, opts: &Opts| format!("{target}: {}", opts.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; "));
            // of a setting that is there twice only the last one counts, or the order would mix the two
            let once: Opts = step.opts.iter().enumerate().filter(|(i, (k, _))| !step.opts[i + 1..].iter().any(|(later, _)| norm(later) == norm(k))).map(|(_, o)| o.clone()).collect();
            for s in steps.iter_mut().filter(|s| s.kind == "set" && s.target.eq_ignore_ascii_case(&step.target)) {
                s.opts.retain(|(k, _)| step.opt(k).is_none());
                s.line = line(&s.target, &s.opts);
            }
            steps.retain(|s| s.kind != "set" || !s.target.eq_ignore_ascii_case(&step.target) || !s.opts.is_empty());
            let (last, first): (Opts, Opts) = once.into_iter().partition(|(k, _)| norm(k).contains("prescaler"));
            if !last.is_empty() {
                if !first.is_empty() {
                    steps.push(Step { line: line(&step.target, &first), opts: first, ..step.clone() });
                }
                step = Step { line: line(&step.target, &last), opts: last, rank: step.rank + 0.2, ..step };
            }
        }
        steps.push(step);
    }
    if steps.iter().any(|s| s.kind == "build") {
        // the compiler on this computer reads CMake projects
        for (kind, target) in [("toolchain", "CMake"), ("generate", "")] {
            if !steps.iter().any(|s| s.kind == kind) {
                steps.push(Step { kind: kind.into(), line: format!("{kind} {target}").trim().into(), target: target.into(), rank: order(kind), ..Default::default() });
            }
        }
    }
    steps.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    Ok(steps)
}

/// PLL1 dividers (letter, value) for `sysclk` MHz inside the limits of the family: wide VCO, no fraction. Of all that fit
/// those that change the fewest of the present ones: each change makes CubeMX work out the whole tree again.
pub fn pll_dividers(src: f64, sysclk: f64, family: &str, out: char, now: &[(char, u32)]) -> Option<Vec<(char, u32)>> {
    let u5 = family.starts_with("STM32U5");
    let (lo, hi, ref_min) = if u5 { (128.0, 544.0, 4.0) } else { (192.0, 960.0, 2.0) };
    // U5 PLL1R and H72x/H73x PLL1P take 1 or even, the other H7 PLL1P only even
    let one = out == 'R' || family.starts_with("STM32H72") || family.starts_with("STM32H73");
    let is_now = |x: char| now.iter().find(|(l, _)| *l == x).map(|(_, d)| *d);
    let mut best: Option<(usize, Vec<(char, u32)>)> = None;
    for div in one.then_some(1).into_iter().chain((2..=128).step_by(2)) {
        let vco = sysclk * div as f64;
        if vco < lo || vco > hi {
            continue;
        }
        for m in 1..if u5 { 17 } else { 64 } {
            let input = src / m as f64;
            let n = vco / input;
            if (ref_min..=16.0).contains(&input) && (n - n.round()).abs() < 1e-9 && (4.0..=512.0).contains(&n) {
                let side = (1..=128u32).find(|d| vco / *d as f64 <= 100.0)?; // keep the other outputs modest
                let of = |x: char| match is_now(x) {
                    _ if x == out => div,
                    Some(d) if u5 && vco / d as f64 <= 160.0 => d, // the peripherals of a U5 take that
                    _ if x == 'P' => side + side % 2,
                    _ => side,
                };
                let all = vec![('M', m), ('N', n.round() as u32), ('P', of('P')), ('Q', of('Q')), ('R', of('R'))];
                let changes = all.iter().filter(|(x, d)| is_now(*x) != Some(*d)).count();
                if best.as_ref().is_none_or(|(least, _)| changes < *least) {
                    best = Some((changes, all));
                }
            }
        }
    }
    best.map(|(_, all)| all)
}

/// `secure`, `non-secure`, `M7` or `M4` as CubeMX words it.
pub fn context_of<S: AsRef<str>>(options: &[S], wanted: &str) -> Result<usize, String> {
    let flat = |t: &str| t.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let full = match flat(wanted).as_str() {
        "secure" | "s" | "m33s" => "cortexm33secure".to_string(),
        "nonsecure" | "ns" | "m33ns" => "cortexm33nonsecure".to_string(),
        other => other.to_string(),
    };
    let hits = |test: &dyn Fn(&str) -> bool| options.iter().enumerate().filter(|(_, o)| test(&flat(o.as_ref()))).map(|(i, _)| i).collect::<Vec<_>>();
    let mut hit = hits(&|o| o == full);
    if hit.is_empty() && !full.is_empty() {
        hit = hits(&|o| o.ends_with(&full));
    }
    if hit.len() == 1 { Ok(hit[0]) } else { Err(format!("No context {}. On offer: {}", q(wanted), list(options))) }
}

// ---- the saved file -------------------------------------------------------------------------------------

/// The lines of an .ioc file (Java properties), in their order.
#[derive(Clone, Debug, Default)]
pub struct Ioc(pub Vec<(String, String)>);

impl Ioc {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn text(&self, key: &str) -> &str {
        self.get(key).unwrap_or("")
    }
    pub fn parse(text: &str) -> Ioc {
        let (mut out, mut open) = (vec![], String::new());
        for raw in text.lines() {
            let line = raw.trim_start_matches([' ', '\t', '\u{c}', '\u{feff}']);
            if open.is_empty() && (line.is_empty() || line.starts_with(['#', '!'])) {
                continue;
            }
            open.push_str(line);
            if open.chars().rev().take_while(|c| *c == '\\').count() % 2 == 1 {
                open.pop(); // goes on in the next line
                continue;
            }
            out.push(split_property(&std::mem::take(&mut open)));
        }
        if !open.is_empty() {
            out.push(split_property(&open));
        }
        Ioc(out)
    }
    pub fn read(path: &Path) -> Result<Ioc, String> {
        let raw = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Ioc::parse(&String::from_utf8(raw).unwrap_or_else(|e| e.as_bytes().iter().map(|b| *b as char).collect())))
    }
}

fn split_property(line: &str) -> (String, String) {
    let (mut skip, mut at) = (false, line.len());
    for (i, c) in line.char_indices() {
        match c {
            _ if skip => skip = false,
            '\\' => skip = true,
            '=' | ':' => {
                at = i;
                break;
            }
            _ => {}
        }
    }
    let value = line.get(at + 1..).unwrap_or("").trim_start();
    (unescape(line[..at].trim_end()), unescape(value))
}

fn unescape(text: &str) -> String {
    let (mut out, mut chars) = (String::new(), text.chars());
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\u{c}'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn exti_line(name: &str) -> Option<u32> {
    re!(r"(?i)^exti\s*(?:line)?\s*(\d+)$").captures(name.trim())?[1].parse().ok()
}

/// Does an interrupt with this name cover the line? `EXTI15_10_IRQn` and `EXTI Line[15:10]` cover 12.
pub fn covers_exti(name: &str, line: u32) -> bool {
    let Some(m) = re!(r"(?i)EXTI(?:\s*line\s*\[?)?(\d+)(?:[_:](\d+))?").captures(name) else { return false };
    let a: u32 = m[1].parse().unwrap_or(999);
    let b = m.get(2).map_or(a, |b| b.as_str().parse().unwrap_or(999));
    (a.min(b)..=a.max(b)).contains(&line)
}

pub fn exti_wanted(name: &str) -> Option<u32> {
    exti_line(name)
}

pub fn mhz(text: &str) -> String {
    re!(r"(?i)\s*mhz").replace_all(text, "").trim().into()
}

/// Is this signal of the file the function that was asked for? `S_TIM1_CH1` is TIM1_CH1, `ADCx_IN3` is ADC1_IN3,
/// `GPXTI13` is GPIO_EXTI13 and `DEBUG_JTMS-SWDIO` is SYS_SWDIO.
/// A pin of several peripherals has a name of its own, such as `SharedAnalog_PA1`, and a line for each of them.
fn same_signal(ioc: &Ioc, signal: &str, func: &str) -> bool {
    let (up, func) = (signal.to_uppercase(), func.to_uppercase());
    if func.contains("EXTI") {
        return up.contains("XTI");
    }
    let parts = |t: &str| -> BTreeSet<String> {
        let part = |w: &str| re!(r"^IN[PN]?(\d+)$").replace(w, "IN$1").replace("DEBUG", "SYS");
        t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(part).collect()
    };
    let adc = |a: &str, b: &str| a.starts_with("ADC") && b.starts_with("ADC") && (a == "ADC" || b == "ADC");
    let is = |signal: &str| {
        let has = parts(&signal.to_uppercase());
        // I2S3_ext_SD is the other half of I2S3_SD
        parts(&func).iter().all(|f| has.iter().any(|h| h == f || adc(h, f))) && has.contains("EXT") == parts(&func).contains("EXT")
    };
    let on_it: Vec<&str> = ioc.0.iter().filter(|(k, _)| k.strip_prefix("SH.").and_then(|k| k.strip_prefix(signal)?.strip_prefix('.')).is_some_and(|n| n.parse::<u32>().is_ok())).map(|(_, v)| v.split(',').next().unwrap_or(v)).collect();
    up.strip_prefix("S_").unwrap_or(&up) == func || if on_it.is_empty() { is(&up.replace("ADCX", "ADC")) } else { on_it.into_iter().any(is) }
}

static IRQ: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^NVIC\d?\..*_IRQn$").expect("ours"));

/// What the file says about a pin: `PC2_C.Signal`, `PA13\ (JTMS/SWDIO).Mode`.
pub fn pin_line<'a>(ioc: &'a Ioc, pin: &str, what: &str) -> &'a str {
    let hit = |k: &str| k.strip_prefix(pin).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit())) && k.rsplit_once('.').is_some_and(|(_, w)| w == what);
    let hits = || ioc.0.iter().rev().filter(|(k, _)| hit(k));
    hits().find(|(k, _)| !k[pin.len()..].starts_with("_C")).or_else(|| hits().next()).map_or("", |(_, v)| v.as_str())
}

/// A pin option in the words of the GPIO table: its column and its choice.
pub fn gpio_words(key: &str, val: &str) -> (String, String) {
    let col = match norm(key).as_str() {
        "label" => "User Label",
        "level" => "GPIO output level",
        "mode" | "edge" => "GPIO mode",
        "pull" => "GPIO Pull-up/Pull-down",
        "speed" => "Maximum output speed",
        "context" => "Pin Context Assignement",
        _ => key,
    };
    let word = match norm(val).replace('-', "").as_str() {
        _ if col == "User Label" => val,
        "up" => "Pull-up",
        "down" => "Pull-down",
        "none" => "No pull-up and no pull-down",
        "pushpull" => "Output Push Pull",
        "opendrain" => "Output Open Drain",
        _ => val,
    };
    let edge = edge_of(val).filter(|_| col == "GPIO mode").map(|edge| format!("External Interrupt Mode with {edge} edge trigger detection"));
    (col.into(), edge.unwrap_or(word.into()))
}

fn edge_of(val: &str) -> Option<&'static str> {
    let letters: String = val.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    match letters.trim_end_matches('s').trim_end_matches("edge") {
        "falling" => Some("Falling"),
        "rising" => Some("Rising"),
        "both" | "risingfalling" | "fallingrising" | "risingandfalling" | "fallingandrising" => Some("Rising/Falling"),
        _ => None,
    }
}

/// The settings of a dma line on a chip without GPDMA: a `Data Width` alone is meant for both sides.
pub fn dma_settings(step: &Step) -> Vec<(String, String)> {
    let both = |(k, v): &(String, String)| if norm(k) == "datawidth" { ["Peripheral", "Memory"].map(|s| (format!("{s} {k}"), v.clone())).to_vec() } else { vec![(k.clone(), v.clone())] };
    step.opts.iter().flat_map(both).collect()
}

/// Does the memory feed this DMA request? None when its name does not tell, such as `TIM3_UP` or `SAI1_A`.
/// The JPEG block names it from the other side: its TX is the picture that comes out.
pub fn feeds(request: &str) -> Option<bool> {
    let up = request.to_uppercase();
    let m = re!(r"^JPEG_(RX)|(TX|_IN|_WRITE|_EVC|_TC)$|^(DAC)|^JPEG_TX|RX|^ADC|^[AM]DF|_OUT$|_READ$|_RS$|_IC\d$|^DCMI$").captures(&up)?;
    Some(if up.starts_with("JPEG") { m.get(1).is_some() } else { m.iter().skip(2).any(|g| g.is_some()) })
}

/// Whether a DMA request name refers to a software-triggered (memory-to-memory) GPDMA channel.
pub fn is_sw_dma(request: &str) -> bool {
    ["software", "sw"].contains(&norm(request).as_str())
}

/// The GPDMA/LPDMA/HPDMA controller and channel number for a request in the saved `.ioc`, e.g. `("GPDMA1", "4")`.
/// CubeMX omits `REQUEST_*CHn=DMA_REQUEST_SW` when at its default, leaving only `VP_<IP>_VS_<KIND>CHn.Mode=*REQUEST*`.
pub fn gpdma_channel(ioc: &Ioc, request: &str) -> Option<(String, String)> {
    let sw = is_sw_dma(request);
    for (k, v) in &ioc.0 {
        let Some(m) = re!(r"^([GLH]PDMA\d+)\.REQUEST_[GLH]PDMACH(\d+)$").captures(k) else { continue };
        let fits = if sw { norm(v).ends_with("requestsw") } else { norm(v).ends_with(&norm(&format!("_REQUEST_{request}"))) };
        if fits {
            return Some((m[1].into(), m[2].into()));
        }
    }
    if sw {
        for (k, v) in &ioc.0 {
            let Some(m) = re!(r"^VP_([GLH]PDMA\d+)_VS_([GLH]PDMA)CH(\d+)\.Mode$").captures(k) else { continue };
            if v.contains("REQUEST") && ioc.get(&format!("{}.REQUEST_{}CH{}", &m[1], &m[2], &m[3])).is_none() {
                return Some((m[1].into(), m[3].into()));
            }
        }
    }
    None
}

/// The settings of a GPDMA channel that a dma line stands for.
pub fn gpdma_settings(step: &Step) -> Vec<(String, String)> {
    let up = step.target.to_uppercase();
    let sw = is_sw_dma(&up);
    let dir = match step.opt("direction") {
        Some(d) if norm(d).starts_with("memorytom") => "Memory To Memory",
        Some(d) if norm(d).starts_with("memorytop") => "Memory To Peripheral",
        Some(d) if norm(d).starts_with("peripheraltom") => "Peripheral To Memory",
        Some(d) => d,
        None if sw => "Memory To Memory",
        None if feeds(&up) == Some(true) => "Memory To Peripheral",
        None => "Peripheral To Memory",
    };
    let has = |side: &str, what: &str| {
        step.opts.iter().any(|(k, _)| {
            let n = norm(k);
            n.contains(side) && n.contains(what)
        })
    };
    let mut set: Vec<(String, String)> = vec![];
    let mut add = |key: &str, val: &str| set.push((key.into(), val.into()));
    if let Some(mode) = step.opt("mode") {
        add("Circular Mode", if norm(mode) == "circular" { "Enable" } else { "Disable" }); // first: it changes the page
    } else if let Some(circ) = step.opt("circular mode") {
        add("Circular Mode", circ);
    }
    add("Direction", dir);
    if (dir == "Memory To Peripheral" || dir == "Memory To Memory") && !has("source", "addressincrement") {
        add("Source Address Increment After Transfer", "Enabled");
    }
    if (dir == "Peripheral To Memory" || dir == "Memory To Memory") && !has("destination", "addressincrement") {
        add("Destination Address Increment After Transfer", "Enabled");
    }
    if let Some(size) = step.opt("data width").or(re!(r"^(ADC|DAC|TIM)").is_match(&up).then_some("Half Word")) {
        if !has("source", "datawidth") {
            add("Source Data Setting > Data Width", size);
        }
        if !has("destination", "datawidth") {
            add("Destination Data Setting > Data Width", size);
        }
    }
    for (key, val) in step.opts.iter().filter(|(k, _)| !["mode", "circularmode", "direction", "datawidth", "context"].contains(&norm(k).as_str())) {
        add(key, val);
    }
    set
}

/// Why the saved file contradicts this step; empty when it does not. CubeMX does not write defaults, so only
/// things that it always writes are looked at. `irqs` are the interrupts of the chip: the name on the screen and the one
/// in the file.
pub fn not_in_file(ioc: &Ioc, step: &Step, irqs: &[(String, String)]) -> String {
    let (name, func) = (step.name(), step.func());
    match step.kind.as_str() {
        "pin" => {
            let pin = name.to_uppercase();
            let own = |what: &str| pin_line(ioc, &pin, what);
            let signal = own("Signal");
            if norm(func) == "resetstate" {
                return if signal.is_empty() { String::new() } else { format!("{name} is {signal} in the saved file") };
            }
            if !func.is_empty() && signal.is_empty() {
                return format!("{name} has no function in the saved file");
            }
            if !func.is_empty() && !same_signal(ioc, signal, func) {
                return format!("{name} is {signal} in the saved file");
            }
            let label = own("GPIO_Label");
            if step.opt("label").is_some_and(|l| label.split(" [").next() != Some(l)) {
                return format!("{name} has the label {} in the saved file", q(label));
            }
        }
        // no list: a chip that ST's files do not explain
        "irq" if !irqs.is_empty() && (func.is_empty() || is_on(func)) => {
            let on: Vec<(&str, &str)> = ioc.0.iter().filter(|(k, v)| IRQ.is_match(k) && v.starts_with("true")).filter_map(|(k, v)| Some((k.split_once('.')?.1, v.as_str()))).collect();
            let on: Vec<(&str, &str)> = irqs.iter().flat_map(|(shown, key)| on.iter().filter(move |(k, _)| k == key).map(move |(_, v)| (shown.as_str(), *v))).collect();
            // one clear choice as on the screen, or else all that could be meant
            let names: Vec<&str> = on.iter().map(|(n, _)| *n).collect();
            let meant = best(&names, name).ok().map(|i| names[i]);
            let exact = irqs.iter().any(|(shown, _)| norm(shown) == norm(name)); // 'Secure fault' is not the 'Secure Hard fault'
            let is = |shown: &str| if exact { norm(shown) == norm(name) } else { exti_line(name).map_or_else(|| meant.map_or_else(|| best(&[shown], name).is_ok(), |m| m == shown), |line| covers_exti(shown, line)) };
            let hits: Vec<&str> = on.iter().filter(|(shown, _)| is(shown)).map(|(_, v)| *v).collect();
            if hits.is_empty() {
                return format!("the interrupt {} is not on in the saved file", q(name));
            }
            if let Some(p) = step.opt("priority")
                && !hits.iter().any(|v| v.split(':').nth(1) == Some(p))
            {
                return format!("the interrupt {} does not have priority {p} in the saved file", q(name));
            }
        }
        "dma" if !ioc.0.iter().any(|(k, v)| k.starts_with("Dma.") && norm(&format!("{k}{v}")).contains(&norm(name))) && gpdma_channel(ioc, name).is_none() => return format!("there is no DMA request {name} in the saved file"),
        "new" => {
            // the file names the very part; an old one only the kind, such as STM32F429ZITx
            let (up, cpn, kind) = (name.to_uppercase(), ioc.text("Mcu.CPN").to_uppercase(), ioc.text("Mcu.UserName"));
            let reel = |t: &str| t.strip_suffix("TR").unwrap_or(t).to_string();
            if if cpn.is_empty() { !kind.is_empty() && !crate::runner::is_chip(kind, &up, |_| false) } else { reel(&cpn) != reel(&up) } {
                return format!("the chip is {} in the saved file", if cpn.is_empty() { kind } else { &cpn });
            }
        }
        "toolchain" if ioc.get("ProjectManager.TargetToolchain").is_some_and(|t| !norm(t).contains(&norm(name))) => return format!("it is {} in the saved file", ioc.text("ProjectManager.TargetToolchain")),
        "task" | "queue" => {
            let whole = |v: &str| v.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == name);
            if !ioc.0.iter().any(|(k, v)| k.starts_with("FREERTOS.") && whole(v)) {
                return format!("there is no {} {name} in the saved file", step.kind);
            }
        }
        "clock" => {
            for (key, line) in [("hclk", "RCC.HCLKFreq_Value"), ("sysclk", "RCC.SYSCLKFreq_VALUE")] {
                let want = step.opt(key).and_then(|v| mhz(v).parse::<f64>().ok());
                let got = ioc.get(line).and_then(|v| v.parse::<f64>().ok());
                if let (Some(want), Some(got)) = (want, got)
                    && (got - want * 1e6).abs() > 1.0
                {
                    return format!("{} is {} MHz in the saved file", key.to_uppercase(), got / 1e6);
                }
            }
        }
        _ => {}
    }
    String::new()
}

/// What the saved file says about the things the plan touched.
pub fn ioc_lines(ioc: &Ioc, steps: &[Step]) -> Vec<String> {
    let mine: BTreeSet<String> = steps.iter().filter(|s| s.kind == "set").map(|s| s.target.to_uppercase()).collect();
    let mut heads: BTreeSet<String> = ["RCC.SYSCLKFreq_VALUE", "RCC.HCLKFreq_Value", "RCC.SYSCLKSource", "RCC.PLLSourceVirtual", "RCC.HSE_VALUE", "RCC.RTCClockSelection"].map(String::from).into();
    heads.extend(mine.iter().map(|t| format!("RCC.{t}Freq_Value")));
    if mine.iter().any(|t| t.starts_with("USB")) {
        heads.extend(["RCC.48MHZClocksFreq_Value", "RCC.USBFreq_Value"].map(String::from));
    }
    let mut starts: Vec<String> = vec![];
    for s in steps {
        let up = s.target.to_uppercase();
        match s.kind.as_str() {
            "pin" => starts.extend([".", "-", "("].map(|c| format!("{}{c}", s.name().to_uppercase()))),
            "set" if up != "RCC" => starts.extend([format!("{up}."), format!("VP_{up}_")]),
            "task" | "queue" => starts.push("FREERTOS.".into()),
            "dma" => starts.extend(["Dma.", "GPDMA", "LPDMA", "HPDMA"].map(String::from)),
            _ => {}
        }
    }
    let on_pin = |v: &str| {
        let v = v.strip_prefix("S_").unwrap_or(v);
        mine.iter().any(|m| v.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with('_')))
    };
    let noise = re!(
        r"IPParameters|GPIOParameters|^VP_.*\.Signal$|^NVIC\d?\.SecureFault|\.Locked$|(BusFault|DebugMonitor|HardFault|MemoryManagement|NonMaskableInt|PendSV|SVCall|UsageFault|SysTick)_IRQn|^Dma\.Request|RequestParameters$"
    );
    let sides = ioc.0.iter().filter(|(k, _)| re!(r"^CortexM\w+\.IPs$").is_match(k)).map(|(k, v)| {
        // which TrustZone side a peripheral is on
        let on: Vec<&str> = v.split(',').filter(|x| mine.contains(x.split(':').next().unwrap_or(""))).collect();
        format!("{k}={}", on.join(","))
    });
    const CORE_CLOCK: &[&str] = &["hse", "lse", "pll", "pllsource", "rtc", "hclk", "sysclk", "source", "sysclksource"];
    let has_periph_clock = steps.iter().any(|s| s.kind == "clock" && s.opts.iter().any(|(k, _)| !CORE_CLOCK.contains(&norm(k).as_str())));
    let lines = ioc.0.iter().filter(|(k, v)| {
        !noise.is_match(k)
            && (heads.contains(k)
                || has_periph_clock && k.starts_with("RCC.") && re!(r"(?i)clockselection(?:virtual)?$").is_match(k)
                || starts.iter().any(|s| k.starts_with(s.as_str()))
                || k.ends_with(".Signal") && on_pin(v)
                || re!(r"^NVIC\d?\..*_IRQn").is_match(k) && v.starts_with("true"))
    });
    sides.chain(lines.map(|(k, v)| format!("{k}={v}"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(line: &str) -> Step {
        parse_plan(line).unwrap().remove(0)
    }

    #[test]
    fn the_published_example_is_what_its_plan_says() {
        let ioc = Ioc::parse(include_str!("../examples/DroneFC/DroneFC.ioc"));
        let irqs = [("EXTI Line0 interrupt", "EXTI0_IRQn"), ("USART2 global interrupt", "USART2_IRQn"), ("USART3 global interrupt", "USART3_IRQn"), ("USB OTG FS global interrupt", "OTG_FS_IRQn")].map(|(a, b)| (a.to_string(), b.to_string()));
        let steps = parse_plan(include_str!("../examples/DroneFC/plan.txt")).unwrap();
        assert!(steps.len() > 40);
        for s in &steps {
            assert_eq!(not_in_file(&ioc, s, &irqs), "", "{}", s.line);
        }
    }

    #[test]
    fn a_plan_is_put_in_the_order_that_avoids_rework() {
        let s = parse_plan(
            "save C:/practice/a b/a b.ioc\nclock hse=8; hclk=180\nUSART2: Mode=Asynchronous; Baud Rate=57600\n# a remark\nirq USART2 global interrupt; priority=5\npin PA5=GPIO_Output; label=LED\nRCC: HSE=Crystal\ngenerate\nnew STM32F446RET6",
        )
        .unwrap();
        assert_eq!(s.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["new", "set", "pin", "set", "irq", "clock", "save", "generate"]);
        assert_eq!((s[1].target.as_str(), s[2].target.as_str(), s[2].opt("label"), s[5].opt("hclk"), s[6].target.as_str()), ("RCC", "PA5=GPIO_Output", Some("LED"), Some("180"), "C:/practice/a b/a b.ioc"));
        assert!(parse_plan("please configure the uart").unwrap_err().contains("not understood"));
        let kinds = |t: &str| parse_plan(t).unwrap().iter().map(|s| s.line.clone()).collect::<Vec<_>>();
        assert_eq!(kinds("save C:/a/a.ioc\nbuild"), ["toolchain CMake", "save C:/a/a.ioc", "generate", "build"]);
        assert_eq!(kinds("generate\nbuild\ntoolchain Makefile"), ["toolchain Makefile", "generate", "build"]);
        let can = kinds("CAN1: Activated=on; Prescaler=2\nclock hclk=168\nCAN1: Time Quanta in Bit Segment 1=15 Times\nSPI1: Prescaler=4");
        assert_eq!(can, ["CAN1: Activated=on", "CAN1: Time Quanta in Bit Segment 1=15 Times", "SPI1: Prescaler=4", "CAN1: Prescaler=2", "clock hclk=168"]);
        assert_eq!(kinds("CAN1: Activated=on; BS1=15; Prescaler=2; Prescaler=3\ncan1: prescaler=6; BS1=11\nCAN2: Prescaler=7; Prescaler=9"), ["CAN1: Activated=on", "can1: BS1=11", "can1: prescaler=6", "CAN2: Prescaler=9"]);
    }

    #[test]
    fn a_pin_line_may_be_written_the_way_the_answers_word_it() {
        assert_eq!(one("pin PB12: edge=both; pull=up").opts, [("edge".into(), "both".into()), ("pull".into(), "up".into())]);
        assert_eq!(one("pin PB12=GPIO_EXTI12: label=KEY").target, "PB12=GPIO_EXTI12");
        assert_eq!(one("pin PB12=GPIO_Output; label=A:B").opt("label"), Some("A:B"));
        let s = one("pin PC14-OSC32_IN: label=X");
        assert_eq!((s.target.as_str(), s.opt("label")), ("PC14", Some("X")));
        for (line, name, func) in [("irq USART2 global interrupt: priority=5", "USART2 global interrupt", ""), ("irq TIM2 global interrupt=off", "TIM2 global interrupt", "off"), ("dma USART2_RX: priority=5", "USART2_RX", "")] {
            let s = one(line);
            assert_eq!((s.name(), s.func(), s.opt("priority").is_some()), (name, func, line.contains(':')), "{line}");
        }
        for (written, pin) in [("PH0/OSC_IN=RCC_OSC_IN", "PH0=RCC_OSC_IN"), ("PC14-OSC32_IN=RCC_OSC32_IN", "PC14=RCC_OSC32_IN"), ("PA13(JTMS/SWDIO)=SYS_JTMS-SWDIO", "PA13=SYS_JTMS-SWDIO"), ("PA5 = GPIO_Output", "PA5= GPIO_Output"), ("PA4", "PA4")] {
            assert_eq!(one(&format!("pin {written}")).target, pin);
        }
    }

    #[test]
    fn values_and_names_are_matched_without_guessing() {
        assert!(same_value("57600 Bits/s", "57600") && same_value("47.5 Cycles", "47.5") && same_value("48", "48 MHz") == same_value("48", "48MHz"));
        let irq = |line: &str| parse_plan(line).map(|p| (p[0].target.clone(), p[0].opts.len())).unwrap();
        assert_eq!([irq("irq EXTI line[15:10] interrupts=off"), irq("irq EXTI line[15:10] interrupts: priority=5"), irq("irq USART2 global interrupt: priority=5")], [("EXTI line[15:10] interrupts=off".into(), 0), ("EXTI line[15:10] interrupts".into(), 1), ("USART2 global interrupt".into(), 1)]);
        let width = |line: &str| gpdma_settings(&parse_plan(line).unwrap().remove(0)).into_iter().filter(|(k, _)| k.ends_with("Data Width")).map(|(_, v)| v).collect::<Vec<_>>();
        assert_eq!([width("dma ADC1; Data Width=Word"), width("dma ADC1")], [["Word", "Word"], ["Half Word", "Half Word"]]);
        assert!(!same_value("90-1", "90") && !same_value("90 - 1", "90") && same_value("90-1", "90-1") && same_value("4-bit wide", "4"));
        assert!(!same_value("115200 Bits/s", "11520") && !same_value("n/a", "0") && !same_value("0x10", "0"));
        assert_eq!(best(&["Disable", "Asynchronous", "Synchronous Master"], "asynchronous"), Ok(1));
        assert_eq!(best(&["/ 1", "/ 2", "/ 16"], "/ 1"), Ok(0));
        assert_eq!(best(&["TIM10 global interrupt", "TIM1 global interrupt", "TIM11 global interrupt"], "TIM1"), Ok(1));
        assert_eq!(best(&["Channel 10 Single-ended", "Channel 1 Single-ended"], "Channel 1"), Ok(1));
        assert!(best(&["TIM1 break interrupt", "TIM1 update interrupt", "TIM10 global interrupt"], "TIM1").is_err());
        assert_eq!(parse_plan("lesson when=x; fix=SPI1: Mode=A; Data Size=8; proof=B=C").unwrap()[0].opt("fix"), Some("SPI1: Mode=A; Data Size=8"));
        assert!(best(&["PA10", "Channel 1 - 2 Words"], "Channel 12").is_err() && best(&["PA10"], "PA1").is_err() && best(&["DIV16"], "16") == Ok(0));
        assert!(pin_function(&["TIM1_CH1N"], "TIM1_CH1").is_err() && pin_function(&["TIM2_CH1_ETR", "TIM5_CH1"], "TIM2_CH1") == Ok(0));
        assert_eq!([pin_function(&["USB_OTG_FS_DM", "DEBUG_JTMS-SWDIO"], "SYS_SWDIO"), pin_function(&["ADC1_INN2", "ADC1_INP3"], "ADC1_IN3")], [Ok(1), Ok(1)]);
        // on the screen are only the interrupts of what is configured
        assert!(best(&["DMA1 stream2 global interrupt"], "DMA2 stream1").is_err() && best(&["XSPI1 global interrupt"], "SPI1").is_err() && best(&["TIM6 global interrupt, DAC1 and DAC2 underrun error interrupts"], "TIM2").is_err());
        assert_eq!((best(&["EXTI line[15:10] interrupts"], "EXTI15_10"), best(&["Channel 1 Single-ended"], "Channel1"), best(&["DMA1 stream2 global interrupt"], "DMA1 stream 2")), (Ok(0), Ok(0), Ok(0)));
        assert!(tick("x", "enbale").is_err() && tick("x", "on") == Ok("true") && tick("x", "0") == Ok("false"));
        assert_eq!((best(&["Enable", "Disable"], "on"), best(&["Enable", "Disable"], "off"), best(&["/ 1", "/ 2"], "1")), (Ok(0), Ok(1), Ok(0)));
        assert!(best(&["Input Capture direct mode", "Input Capture indirect mode"], "Input Capture").unwrap_err().contains("On offer"));
        let names = ["Cortex-M33 secure", "Cortex-M33 non secure"];
        assert_eq!((context_of(&names, "secure"), context_of(&names, "M33NS"), context_of(&names, "non_secure")), (Ok(0), Ok(1), Ok(1)));
        assert!(context_of(&names, "M7").is_err());
    }

    #[test]
    fn pll_dividers_hit_the_frequency_inside_the_limits() {
        for (src, sys, family, out) in [(25.0, 400.0, "STM32H743ZITx", 'P'), (8.0, 480.0, "STM32H743ZITx", 'P'), (4.0, 160.0, "STM32U575ZITxQ", 'R'), (4.0, 48.0, "STM32U575ZITxQ", 'R')] {
            let d = pll_dividers(src, sys, family, out, &[]).unwrap();
            let of = |x: char| d.iter().find(|(l, _)| *l == x).unwrap().1;
            assert!((src / of('M') as f64 * of('N') as f64 / of(out) as f64 - sys).abs() < 1e-6);
            assert!(of(out) == 1 || of(out) % 2 == 0); // CubeMX offers no odd divider here
        }
        assert!(pll_dividers(8.0, 479.123, "STM32H743ZITx", 'P', &[]).is_none() && pll_dividers(25.0, 550.0, "STM32H743ZITx", 'P', &[]).is_none());
        assert!(pll_dividers(25.0, 550.0, "STM32H723ZGTx", 'P', &[]).unwrap().contains(&('P', 1)));
        // a new U5 project: one change is enough
        let new = [('M', 1), ('N', 129), ('P', 2), ('Q', 2), ('R', 2)];
        assert_eq!(pll_dividers(4.0, 160.0, "STM32U575ZITxQ", 'R', &new).unwrap(), [('M', 1), ('N', 80), ('P', 2), ('Q', 2), ('R', 2)]);
    }

    #[test]
    fn the_saved_file_has_the_last_word() {
        let irqs = [
            ("EXTI line3 interrupt", "EXTI3"),
            ("EXTI Line13 interrupt", "EXTI13"),
            ("EXTI line[15:10] interrupts", "EXTI15_10"),
            ("USART2 global interrupt", "USART2"),
            ("USB On The Go FS global interrupt", "OTG_FS"),
            ("Window watchdog interrupt", "WWDG"),
            ("TIM2 global interrupt", "TIM2"),
            ("DMA1 stream0 global interrupt", "DMA1_Stream0"),
            ("DMA1 stream1 global interrupt", "DMA1_Stream1"),
            ("DMA2 channel2 and channel3 global interrupts", "DMA2_Channel2_3"),
            ("TIM1 update interrupt and TIM10 global interrupt", "TIM10"),
            ("ADC1 and ADC2 global interrupts", "ADC1_2"),
            ("TIM6 global interrupt, DAC1 and DAC2 underrun error interrupts", "TIM6_DAC"),
            ("TIM8 update interrupt and TIM13 global interrupt", "TIM8_UP_TIM13"),
        ]
        .map(|(shown, key)| (shown.to_string(), format!("{key}_IRQn")));
        let ioc = Ioc::parse(
            "#MicroXplorer\nPA5.Signal=GPIO_Output\nPA5.GPIO_Label=LED\nPC14-OSC32_IN.Signal=RCC_OSC32_IN\nNVIC.EXTI15_10_IRQn=true\\:0\\:0\\:false\nNVIC1.EXTI13_IRQn=true\\:0\\:0\nNVIC.USART2_IRQn=true\\:5\\:0\nNVIC.OTG_FS_IRQn=true\\:0\\:0\nNVIC.EXTI3_IRQn=true\\:5\\:0\nNVIC.WWDG_IRQn=true\\:0\\:0\nNVIC.TIM2_IRQn=false\\:0\\:0\nDma.USART2_RX.0.Mode=DMA_CIRCULAR\nFREERTOS.Tasks01=defaultTask,24;commTask,40,512\nRCC.HCLKFreq_Value=180000000\n",
        );
        for good in ["pin PA5=GPIO_Output; label=LED", "pin PC14=RCC_OSC32_IN", "pin PA6=Reset_State", "irq EXTI13", "irq EXTI12", "irq EXTI line3 interrupt; priority=5", "irq Window watchdog", "irq USART2 global interrupt; priority=5", "irq USB On The Go FS global interrupt", "irq TIM2 global interrupt=off", "dma USART2_RX; Mode=Circular", "task commTask", "clock hclk=180 MHz", "USART2: Baud Rate=1"] {
            assert_eq!(not_in_file(&ioc, &one(good), &irqs), "", "{good}");
        }
        let part = Ioc::parse("Mcu.CPN=STM32U575ZIT6\nMcu.UserName=STM32U575ZITx\n");
        assert!(not_in_file(&part, &one("new STM32U575ZIT6TR"), &irqs).is_empty() && not_in_file(&part, &one("new STM32U575ZIT6Q"), &irqs).contains("STM32U575ZIT6 in"));
        let file = "PA8.Signal=S_TIM1_CH1\nPC3.Signal=ADCx_IN13\nPA3.Signal=ADC1_INP3\nPC13.Signal=GPXTI13\nPA13(JTMS/SWDIO).Signal=DEBUG_JTMS-SWDIO\nPA0.Signal=SharedAnalog_PA0\nSH.SharedAnalog_PA0.0=ADC1_IN0,IN0-Single-Ended\nSH.SharedAnalog_PA0.ConfNb=1\nPC11.Signal=I2S3_ext_SD\nPB8.Signal=TIM4_CH3\nPA2.Signal=S_TIM2_CH1_ETR\nNVIC.DMA1_Stream1_IRQn=true\nNVIC.TIM10_IRQn=true\nNVIC.ADC1_2_IRQn=true\nNVIC.TIM6_DAC_IRQn=true\nNVIC.TIM8_UP_TIM13_IRQn=true\nNVIC.DMA2_Channel2_3_IRQn=true\nGPDMA1.REQUEST_GPDMACH0=GPDMA1_REQUEST_USART2_RX\nGPDMA1.RECAP_GPDMACH1=SPI1_TX\nPC2.Signal=ADC1_INP12\nPC2_C.Signal=GPIO_Analog\n";
        let ioc2 = Ioc::parse(file);
        for good in ["pin PA8=TIM1_CH1", "pin PC3=ADC1_IN13", "pin PA3=ADC1_IN3", "pin PC13=GPIO_EXTI13", "pin PA13=SYS_JTMS-SWDIO", "pin PA0=ADC1_IN0", "pin PA2=TIM2_CH1", "irq DMA1 stream1 global interrupt", "irq ADC2 global interrupt", "irq TIM6 global interrupt, DAC1 and DAC2 underrun error interrupts", "irq TIM8 update interrupt and TIM13 global interrupt", "irq DMA2 channel3", "irq TIM10", "dma USART2_RX", "pin PC2=ADC1_IN12", "pin PC2_C=GPIO_Analog"] {
            assert_eq!(not_in_file(&ioc2, &one(good), &irqs), "", "{good}");
        }
        for bad in ["pin PB8=I2C1_SCL", "pin PA8=TIM1_CH2", "pin PC13=GPIO_Output", "pin PC3=ADC1_IN1", "irq DMA1 stream0 global interrupt", "irq TIM1 break interrupt", "irq ADC3 global interrupt", "dma SPI1_TX", "dma USART2", "pin PC11=I2S3_SD", "pin PA0=SPI1_SCK", "pin PA0=ADC2_IN0", "pin PA3=ADC2_IN3", "irq TIM2 global interrupt", "irq TIM2", "irq DMA2 stream1 global interrupt", "irq DMA2 stream1"] {
            assert_ne!(not_in_file(&ioc2, &one(bad), &irqs), "", "{bad}");
        }
        for bad in ["pin PA5=GPIO_Input", "pin PA5=Reset_State", "pin PA5=GPIO_Output; label=LED2", "pin PA50=GPIO_Output", "pin PA6=SPI1_MISO", "irq EXTI2", "irq EXTI line3 interrupt; priority=4", "irq TIM2 global interrupt", "irq USART2 global interrupt; priority=4", "dma USART2_TX", "queue rxQueue", "clock sysclk=180; hclk=168"] {
            assert_ne!(not_in_file(&ioc, &one(bad), &irqs), "", "{bad}");
        }
    }

    #[test]
    fn the_lines_of_the_saved_file_cover_what_the_plan_touched() {
        let ioc = Ioc::parse("PA5.Signal=GPIO_Output\nPA5.Locked=true\nPA50.Signal=x\nPA2.Signal=S_USART2_TX\nUSART2.BaudRate=57600\nUSART2.IPParameters=BaudRate\nUSART3.BaudRate=9600\nNVIC.USART2_IRQn=true\\:5\\:0\nNVIC.HardFault_IRQn=true\nRCC.HCLKFreq_Value=180000000\nDma.USART2_RX.0.Mode=DMA_CIRCULAR\n");
        let got = ioc_lines(&ioc, &parse_plan("pin PA5=GPIO_Output\nUSART2: Baud Rate=57600\ndma USART2_RX").unwrap());
        assert_eq!(got, ["PA5.Signal=GPIO_Output", "PA2.Signal=S_USART2_TX", "USART2.BaudRate=57600", "NVIC.USART2_IRQn=true:5:0", "RCC.HCLKFreq_Value=180000000", "Dma.USART2_RX.0.Mode=DMA_CIRCULAR"]);
    }

    /// TX of the JPEG block is what comes out of it: the name alone sent that data the wrong way.
    #[test]
    fn the_name_of_a_dma_request_tells_who_feeds_it() {
        for (names, want) in [
            ("USART2_TX DAC1_CH1 AES_IN FMAC_WRITE I2C1_EVC I3C1_TC DCMI_PSSI_PSSITX JPEG_RX JPEG_RX_REQ", Some(true)),
            ("USART2_RX ADC1 AES_OUT FMAC_READ I3C1_RS DCMI_PSSIRX SPDIFRX_DT MDF1_FLT0 LPTIM1_IC1 JPEG_TX JPEG_TX_REQ", Some(false)),
            ("TIM3_UP TIM1_CH1 SAI1_A OCTOSPI1 DCMI_PSSI", None),
        ] {
            names.split(' ').for_each(|r| assert_eq!(feeds(r), want, "{r}"));
        }
        let way = |line: &str| gpdma_settings(&parse_plan(line).unwrap().remove(0))[0].1.clone();
        assert_eq!([way("dma JPEG_TX"), way("dma JPEG_TX; Direction=Memory To Peripheral")], ["Peripheral To Memory", "Memory To Peripheral"]);
    }

    #[test]
    fn java_properties_are_read_as_java_does() {
        let ioc = Ioc::parse("a\\ b=1\\\n   2\n ! no\nk\\:x : v\\u0041\\\\\nempty=\n");
        assert_eq!(ioc.0, [("a b", "12"), ("k:x", "vA\\"), ("empty", "")].map(|(k, v)| (k.to_string(), v.to_string())));
    }

    #[test]
    fn hex_values_are_not_mistaken_for_zero() {
        assert!(!same_value("0xFFFF", "0") && !same_value("0xFF", "0") && !same_value("0xAB", "0") && !same_value("0XFF", "0"));
        assert!(same_value("0x0", "0") && same_value("0x0000", "0") && same_value("0xFFFF", "65535") && same_value("65535", "0xFFFF") && same_value("0x00FF", "0xFF"));
        assert!(!same_value("0xFFFFFFFFFFFFFFFF", "0xFFFFFFFFFFFFFFFE") && !same_value("0xFF + 1", "0"));
    }

    #[test]
    fn gpdma_settings_keep_memory_to_memory_and_overrides_and_software_channels() {
        let m2m = gpdma_settings(&one("dma SoftWare; Priority=Low Priority, High Weight"));
        assert!(m2m.contains(&("Direction".into(), "Memory To Memory".into())), "{m2m:?}");
        assert!(m2m.contains(&("Source Address Increment After Transfer".into(), "Enabled".into())) && m2m.contains(&("Destination Address Increment After Transfer".into(), "Enabled".into())), "{m2m:?}");
        let explicit = gpdma_settings(&one("dma USART2_RX; Direction=Memory To Memory; Destination Address Increment After Transfer=Disabled"));
        assert!(explicit.contains(&("Direction".into(), "Memory To Memory".into())), "{explicit:?}");
        assert_eq!(explicit.iter().filter(|(k, _)| k.contains("Destination Address Increment")).count(), 1, "{explicit:?}");
        assert!(explicit.contains(&("Destination Address Increment After Transfer".into(), "Disabled".into())), "{explicit:?}");
        let adc = gpdma_settings(&one("dma ADC1; Source Data Setting > Data Width=Word; Destination Data Setting > Data Width=Half Word"));
        assert_eq!(adc.iter().filter(|(k, _)| k.contains("Source Data Setting")).count(), 1, "{adc:?}");
        assert!(adc.contains(&("Source Data Setting > Data Width".into(), "Word".into())), "{adc:?}");
        // SW GPDMA channel omits REQUEST_GPDMACH0 in CubeMX .ioc files, and GPDMA2/LPDMA1/HPDMA1 use their own names
        let sw_ioc = Ioc::parse("Mcu.IP0=GPDMA1\nVP_GPDMA1_VS_GPDMACH0.Mode=SIMPLEREQUEST_GPDMACH0\nGPDMA1.REQUEST_GPDMACH1=GPDMA1_REQUEST_USART1_TX\nGPDMA2.REQUEST_GPDMACH0=GPDMA2_REQUEST_SPI1_TX\nLPDMA1.REQUEST_LPDMACH0=LPDMA1_REQUEST_I2C3_RX\nHPDMA1.REQUEST_HPDMACH2=HPDMA1_REQUEST_USART2_RX\n");
        for good in ["dma SoftWare", "dma SW", "dma USART1_TX", "dma SPI1_TX", "dma I2C3_RX", "dma USART2_RX"] {
            assert_eq!(not_in_file(&sw_ioc, &one(good), &[]), "", "{good}");
        }
        let no_sw_ioc = Ioc::parse("Mcu.IP0=GPDMA1\nVP_GPDMA1_VS_GPDMACH0.Mode=SIMPLEREQUEST_GPDMACH0\nGPDMA1.REQUEST_GPDMACH0=GPDMA1_REQUEST_USART1_TX\n");
        assert_ne!(not_in_file(&no_sw_ioc, &one("dma SoftWare"), &[]), "");
    }

    #[test]
    fn ioc_lines_only_includes_peripheral_clock_muxes_when_plan_sets_one() {
        let ioc = Ioc::parse("RCC.HCLKFreq_Value=160000000\nRCC.LPTIM1CLockSelection=RCC_LPTIM1CLKSOURCE_LSE\n");
        let plain = ioc_lines(&ioc, &[one("clock hclk=160")]);
        assert!(!plain.iter().any(|l| l.contains("LPTIM1CLockSelection")), "{plain:?}");
        let mux = ioc_lines(&ioc, &[one("clock hclk=160; lptim1=LSE")]);
        assert!(mux.iter().any(|l| l.contains("LPTIM1CLockSelection")), "{mux:?}");
    }
}
