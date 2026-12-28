//! What a saved project really holds: each peripheral setting of a plan compared with the .ioc, and the rates that come
//! out of it. ST's own files (db/mcu/IP/*_Modes.xml) are the dictionary between the names on the screen and the names in
//! the file. What cannot be decided is said to be open, never to be right.

use crate::mx::World;
use crate::text::{Ioc, Step, best, dma_settings, gpdma_channel, gpdma_settings, gpio_words, is_off, is_on, mhz, norm, not_in_file, pin_line, same_value, whole_numbers};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// A line of the parameter table.
#[derive(Debug, Default)]
struct Param {
    label: String,
    key: String,
    /// Its tab and its heading.
    under: [String; 2],
    default: String,
    /// ST gives several versions of a parameter: the first whose condition holds counts.
    when: String,
    choices: Vec<(String, String)>,
}

/// A list or tick box of the Mode pane, with its choices: the name on the screen and the name in the file.
#[derive(Debug, Default)]
struct Field {
    label: String,
    choices: Vec<(String, String)>,
    /// The groups that it stands in, from the outside in, such as 'Group 4'.
    under: Vec<String>,
}

/// A heading of the parameter table, such as 'PWM Generation Channel 2'.
#[derive(Debug, Default)]
struct Section {
    label: String,
    mode: String,
    /// Its parameters, and the only values that some of them can have here.
    keys: Vec<(String, Vec<String>)>,
}

/// The names of one kind of peripheral.
#[derive(Debug, Default)]
pub struct Names {
    params: Vec<Param>,
    fields: Vec<Field>,
    sections: Vec<Section>,
    /// The modes with a signal: the file always has a line for each one that is on.
    wired: BTreeSet<String>,
    /// Leaf modes that raise each semaphore, e.g. `"Semaphore_SMC_Reset$IpInstance"` -> `["Reset Mode"]`.
    semaphores: BTreeMap<String, Vec<String>>,
    /// Semaphores that can also be raised by a RefParameter PossibleValue (not just a Mode).
    param_semaphores: BTreeSet<String>,
    /// Signal suffix -> IOMode from `<RefSignal Name="..." IOMode="..."/>`.
    signals: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Saved,
    /// What the file says instead.
    Differs(String),
    /// The file or ST's names do not tell.
    Open,
}

fn attributes(tag: &str) -> BTreeMap<&str, String> {
    let plain = |t: &str| t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    crate::re!(r#"([\w:]+)\s*=\s*"([^"]*)""#).captures_iter(tag).filter_map(|m| Some((m.get(1)?.as_str(), plain(m.get(2)?.as_str().trim())))).collect()
}

impl Names {
    pub fn parse(xml: &str) -> Names {
        let xml = crate::re!(r"(?s)<!--.*?-->").replace_all(xml, "");
        let mut n = Names::default();
        // the Mode elements that are open: where its field is, its names, whether it has choices of its own, and its semaphores
        let mut open: Vec<(usize, String, String, bool, Vec<String>)> = vec![];
        let mut in_param = false;
        let mut in_mode: Vec<usize> = vec![]; // a RefMode only names its parameters: its section, and a heading in it
        for tag in xml.split('<') {
            let word = tag.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").trim_end_matches('/');
            let word = if tag.starts_with('/') { &tag[..=word.len().max(1) - 1] } else { word };
            let ends = tag.trim_end().ends_with("/>");
            let get = |of: &BTreeMap<&str, String>, key: &str| of.get(key).cloned().unwrap_or_default();
            match word {
                "RefSignal" => {
                    let a = attributes(tag);
                    let (name, io) = (get(&a, "Name"), get(&a, "IOMode"));
                    if !name.is_empty() && !io.is_empty() {
                        n.signals.insert(name, io);
                    }
                }
                "RefParameter" => {
                    let a = attributes(tag);
                    let hidden = a.get("Visible").is_some_and(|v| v == "false") || a.get("DefaultValue").is_some_and(|d| d == "null");
                    n.params.push(Param { label: if hidden { String::new() } else { get(&a, "Comment") }, key: get(&a, "Name"), under: [get(&a, "TabName"), get(&a, "Group")], default: get(&a, "DefaultValue"), when: String::new(), choices: vec![] });
                    in_param = !ends;
                }
                "Condition" if in_param => {
                    if let Some((p, more)) = n.params.last_mut().zip(attributes(tag).get("Expression")) {
                        p.when = if p.when.is_empty() { more.clone() } else { format!("({})&({more})", p.when) }.replace("&&", "&").replace("||", "|");
                    }
                }
                "PossibleValue" if !in_mode.is_empty() => {
                    let only = tag.split_once('>').map_or("", |(_, text)| text.trim()).to_string();
                    for i in &in_mode {
                        if let Some((_, values)) = n.sections[*i].keys.last_mut().filter(|_| !only.is_empty()) {
                            values.push(only.clone());
                        }
                    }
                }
                "PossibleValue" if in_param => {
                    let a = attributes(tag);
                    if let Some(sem) = a.get("Semaphore").filter(|s| !s.is_empty()) {
                        n.param_semaphores.insert(sem.clone());
                    }
                    if let Some(p) = n.params.last_mut() {
                        p.choices.push((get(&a, if a.contains_key("Comment") { "Comment" } else { "Value" }), get(&a, "Value")));
                    }
                }
                "RefMode" => {
                    let a = attributes(tag);
                    n.sections.push(Section { label: get(&a, "Group"), mode: get(&a, "Name"), keys: vec![] });
                    in_mode = if ends { vec![] } else { vec![n.sections.len() - 1] };
                }
                "Parameter" if !in_mode.is_empty() => {
                    let name = get(&attributes(tag), "Name");
                    // '____ Parameters for Channel 1 ____'
                    if let Some(p) = n.params.iter().find(|p| p.key == name && p.label.starts_with("__")) {
                        let mode = n.sections[in_mode[0]].mode.clone();
                        n.sections.push(Section { label: p.label.clone(), mode, keys: vec![] });
                        in_mode = vec![in_mode[0], n.sections.len() - 1];
                    }
                    for i in &in_mode {
                        n.sections[*i].keys.push((name.clone(), vec![]));
                    }
                }
                "Mode" => {
                    let a = attributes(tag);
                    let name = get(&a, "Name");
                    let label = Some(get(&a, "UserName")).filter(|l| !l.is_empty()).unwrap_or(name.clone());
                    if let Some(above) = open.last_mut() {
                        above.3 = true;
                    }
                    n.fields.push(Field { label: label.clone(), choices: vec![], under: open.iter().map(|(_, above, ..)| above.clone()).collect() });
                    open.push((n.fields.len() - 1, label, name, false, vec![]));
                    if ends {
                        n.close(&mut open);
                    }
                }
                "Semaphore" if !open.is_empty() && !in_param => {
                    let sem = tag.split_once('>').map_or("", |(_, text)| text.trim());
                    if !sem.is_empty() {
                        open.last_mut().unwrap().4.push(sem.into());
                    }
                }
                "Signal" => n.wired.extend(open.iter().map(|(_, _, name, ..)| name.clone())),
                _ if tag.starts_with("/Mode>") => n.close(&mut open),
                _ if tag.starts_with("/RefMode>") => in_mode.clear(),
                _ if tag.starts_with("/RefParameter>") => in_param = false,
                _ => {}
            }
        }
        n.fields.retain(|f| !f.choices.is_empty());
        n
    }

    fn close(&mut self, open: &mut Vec<(usize, String, String, bool, Vec<String>)>) {
        let Some((at, label, name, has_choices, sems)) = open.pop() else { return };
        if !has_choices {
            for sem in open.iter().flat_map(|(_, _, _, _, s)| s.iter()).chain(sems.iter()) {
                let list = self.semaphores.entry(sem.clone()).or_default();
                if !list.contains(&name) {
                    list.push(name.clone());
                }
            }
            self.fields[open.last().map_or(at, |above| above.0)].choices.push((label, name));
        }
    }

    /// The lists and boxes of the Mode pane with this name; `Group 4 > Sampling` is the one in that group.
    fn fields(&self, key: &str) -> Vec<&Field> {
        let (above, name) = key.rsplit_once('>').unwrap_or(("", key));
        self.inside(above).filter(|f| norm(&f.label) == norm(name)).collect()
    }

    /// Those below all of these headings.
    fn inside(&self, above: &str) -> impl Iterator<Item = &Field> {
        let above: Vec<String> = above.split('>').map(norm).filter(|a| !a.is_empty()).collect();
        self.fields.iter().filter(move |f| above.iter().all(|a| f.under.iter().any(|u| norm(u) == *a)))
    }

    /// Has the Mode pane something with just this name?
    pub fn has_field(&self, key: &str) -> bool {
        !self.fields(key).is_empty()
    }

    /// Is there just one of this name in the Mode pane? Each half of a SAI has its own 'Mode'.
    pub fn is_one(&self, key: &str) -> bool {
        self.fields(key).len() == 1
    }

    /// In how many groups of the Mode pane is this name? A tick box can have the name of a choice.
    pub fn groups(&self, key: &str) -> usize {
        let (above, name) = key.rsplit_once('>').unwrap_or(("", key));
        let boxes = |f: &&Field| !self.has_param(name) && f.choices.iter().any(|(l, _)| norm(l) == norm(name));
        let fields = Some(self.fields(key)).filter(|f| !f.is_empty()).unwrap_or_else(|| self.inside(above).filter(boxes).collect());
        fields.iter().map(|f| &f.under).collect::<BTreeSet<_>>().len()
    }

    /// Has a table of the page something with just this name?
    pub fn has_param(&self, name: &str) -> bool {
        self.params.iter().any(|p| norm(&p.label) == norm(name))
    }

    /// The word that a tick box stands for, such as 'Activated'.
    pub fn is_choice(&self, key: &str, val: &str) -> bool {
        self.fields(key).iter().any(|f| f.choices.iter().any(|(l, _)| norm(l) == norm(val)))
    }

    /// Two settings with one name, such as 'Sampling' of each group: no list has both values.
    fn apart(&self, key: &str, a: &str, b: &str) -> bool {
        let has = |f: &Field, v: &str| f.choices.iter().any(|(l, _)| norm(l) == norm(v));
        let all = self.fields(key);
        all.iter().any(|f| has(f, a)) && all.iter().any(|f| has(f, b)) && !all.iter().any(|f| has(f, a) && has(f, b))
    }

    /// The defaults that can be in force. More than one when the file does not show which condition holds.
    /// `deep` ends the search when conditions point at each other.
    fn defaults(&self, ioc: &Ioc, ip: &str, key: &str, deep: u8) -> Vec<&str> {
        let on = modes_on(ioc, ip);
        self.defaults_on(ioc, ip, key, deep, &on)
    }

    fn defaults_on(&self, ioc: &Ioc, ip: &str, key: &str, deep: u8, on: &BTreeSet<&str>) -> Vec<&str> {
        let mut out = vec![];
        for p in self.params.iter().filter(|p| p.key == key && !p.label.is_empty()) {
            let sure = holds(&p.when, &|a| self.fact_on(ioc, ip, key, a, deep, on));
            if sure != Some(false) && !out.contains(&p.default.as_str()) {
                out.push(&p.default);
            }
            if sure == Some(true) {
                break;
            }
        }
        out
    }

    /// One statement in a condition of ST about the parameter `key`.
    fn fact_on(&self, ioc: &Ioc, ip: &str, key: &str, said: &str, deep: u8, on: &BTreeSet<&str>) -> Option<bool> {
        let number = ip.trim_start_matches(|c: char| !c.is_ascii_digit());
        if let Some(m) = crate::re!(r"^([$\w]+)\s*(=|>|<)\s*([$\w]+)$").captures(said) {
            let now = match &m[1] {
                "$IpNumber" | "$Index" => number,
                "$IpInstance" => ip,
                other if other == key => return None,
                other => ioc.get(&format!("{ip}.{other}")).or_else(|| match self.defaults_on(ioc, ip, other, deep.checked_sub(1)?, on)[..] {
                    [one] if !one.starts_with('=') => Some(one),
                    _ => None,
                })?,
            };
            return match &m[2] {
                "=" => Some(now == &m[3]),
                sign => Some(if sign == ">" { now.parse::<f64>().ok()? > m[3].parse().ok()? } else { now.parse::<f64>().ok()? < m[3].parse().ok()? }),
            };
        }
        if crate::re!(r"^STM32[A-Z]{1,2}\d$").is_match(said) {
            return Some(ioc.text("Mcu.UserName").starts_with(said));
        }
        // a channel of a GPDMA/LPDMA/HPDMA without a peripheral
        if let Some(channel) = said.strip_prefix("SEM_REQ_SW_").and_then(|s| s.rsplit_once("CH")) {
            let kind = ip.trim_end_matches(|c: char| c.is_ascii_digit());
            return Some(ioc.get(&format!("{ip}.REQUEST_{kind}CH{}", channel.1)).is_none_or(|r| r.ends_with("_SW")));
        }
        // a semaphore raised by modes of this peripheral
        if let Some(modes) = self.semaphores.get(said).filter(|m| !m.is_empty()) {
            if modes.iter().any(|m| on.contains(m.as_str())) {
                return Some(true);
            }
            if !self.param_semaphores.contains(said) && modes.iter().all(|m| self.wired.contains(m)) {
                return Some(false);
            }
        }
        (said.starts_with("TRACEREMB") && !has(ioc, "GUI_INTERFACE")).then_some(false) // only that one says so
    }
}

/// Does a condition such as `!($IpNumber=2) & (STM32F4 | X)` hold? None when that depends on something unknown.
fn holds(when: &str, fact: &dyn Fn(&str) -> Option<bool>) -> Option<bool> {
    let when = when.trim();
    if when.is_empty() {
        return Some(true);
    }
    for op in ['|', '&'] {
        let mut deep = 0;
        for (i, c) in when.char_indices() {
            deep += (c == '(') as i32 - (c == ')') as i32;
            if c == op && deep == 0 {
                let (a, b, settles) = (holds(&when[..i], fact), holds(&when[i + 1..], fact), Some(op == '|'));
                return if a == settles || b == settles { settles } else { a.and(b) };
            }
        }
    }
    if let Some(not) = when.strip_prefix('!') {
        return holds(not, fact).map(|h| !h);
    }
    match when.strip_prefix('(').and_then(|w| w.strip_suffix(')')) {
        Some(inner) => holds(inner, fact),
        None => fact(when),
    }
}

/// Is this signal one of the peripheral? `S_TIM1_CH1` and `TIM1_CH1` are of TIM1. The pins of the OCTOSPIs are those of
/// their manager, `OCTOSPIM_P2_IO0`.
pub fn is_of(signal: &str, ip: &str) -> bool {
    let ip = ["OCTOSPI", "XSPI"].into_iter().find(|m| ip.strip_prefix(m).is_some_and(|n| n.len() == 1) && signal.starts_with(&format!("{m}M_"))).map_or(ip.to_string(), |m| format!("{m}M"));
    let ip = ip.as_str();
    signal.strip_prefix("S_").unwrap_or(signal).strip_prefix(ip).is_some_and(|r| r.is_empty() || r.starts_with('_'))
}

/// Pins of the plan whose signal no mode uses: the peripheral does not get them, and the code compiles all the same.
/// Only those of the plan, because the files of ST's boards have such pins on purpose.
pub fn loose_pins(ioc: &Ioc, steps: &[Step]) -> Vec<String> {
    let mut of: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for s in steps.iter().filter(|s| s.kind == "pin" && !s.func().is_empty()) {
        let pin = s.name().to_uppercase();
        let signal = pin_line(ioc, &pin, "Signal");
        let own = signal.strip_prefix("S_").unwrap_or(signal).split('_').next().unwrap_or("");
        let shared = ioc.0.iter().any(|(k, _)| k.strip_prefix("SH.").and_then(|k| k.strip_prefix(signal)).is_some_and(|k| k.starts_with('.')));
        if !shared && pin_line(ioc, &pin, "Mode").is_empty() && !["", "GPIO", "GPXTI", "EVENTOUT", "DEBUG", "SYS", "RCC", "PWR"].contains(&own) && !own.starts_with("GPXTI") {
            of.entry(own).or_default().push(pin);
        }
    }
    of.into_iter().map(|(ip, pins)| format!("{} {} a signal of {ip} that no mode of the peripheral uses, so it is not connected. Set the mode that belongs to it, such as the port or the line in the Mode pane", pins.join(", "), if pins.len() == 1 { "has" } else { "have" })).collect()
}

/// The modes that are on for a peripheral, by their names in the file.
fn modes_on<'a>(ioc: &'a Ioc, ip: &str) -> BTreeSet<&'a str> {
    let mut on = BTreeSet::new();
    let signals: BTreeMap<&str, &str> = ioc.0.iter().filter_map(|(k, v)| Some((k.strip_suffix(".Signal")?, v.as_str()))).collect();
    for (k, v) in &ioc.0 {
        if let Some(pin) = k.strip_suffix(".Mode") {
            on.extend(signals.get(pin).filter(|s| is_of(s, ip)).map(|_| v.as_str()));
        } else if k.starts_with("SH.") {
            on.extend(v.split_once(',').filter(|(signal, _)| is_of(signal, ip)).map(|(_, mode)| mode));
        }
        if let Some(own) = k.strip_prefix(ip).and_then(|k| k.strip_prefix('.')) {
            if own.starts_with("VirtualMode") {
                on.insert(v);
            }
            on.extend(own.split_once('-').map(|(_, mode)| mode));
        }
    }
    on
}

fn has(ioc: &Ioc, ip: &str) -> bool {
    ioc.0.iter().any(|(k, v)| v == ip && k.strip_prefix("Mcu.IP").is_some_and(|n| n.parse::<u32>().is_ok()))
}

/// Every name of the choice that is meant.
fn meant<'a>(choices: &[&'a (String, String)], wanted: &str) -> Option<BTreeSet<&'a str>> {
    let labels: Vec<&str> = choices.iter().map(|(l, _)| l.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
    let label = labels[best(&labels, wanted).ok()?];
    Some(choices.iter().filter(|(l, _)| l == label).map(|(_, name)| name.as_str()).collect())
}

/// Something of the Mode pane. None when it has nothing with this name.
fn of_mode(ioc: &Ioc, names: &Names, ip: &str, key: &str, val: &str) -> Option<Verdict> {
    let (above, name) = key.rsplit_once('>').unwrap_or(("", key));
    let k = norm(name);
    let find = |test: &dyn Fn(&str) -> bool| -> Vec<Vec<&(String, String)>> {
        let all: Vec<_> = names.inside(above).filter(|f| test(&f.label)).map(|f| f.choices.iter().collect()).collect();
        // a tick box can show the name of its only choice
        if all.is_empty() && (is_on(val) || is_off(val)) { names.inside(above).map(|f| f.choices.iter().filter(|(l, _)| test(l)).collect()).filter(|c: &Vec<_>| !c.is_empty()).collect() } else { all }
    };
    let mut fields = find(&|t| norm(t) == k);
    if fields.is_empty() && above.is_empty() {
        fields = find(&|t| norm(t).starts_with(&k) && whole_numbers(t, key));
    }
    if fields.is_empty() {
        return None;
    }
    // of several with this name the one that has the value: each group of a TSC has its own 'Sampling'
    if !is_off(val) && !is_on(val) && fields.iter().any(|f| meant(f, val).is_some()) {
        fields.retain(|f| meant(f, val).is_some());
    }
    let on = modes_on(ioc, ip);
    let is = |c: &&&(String, String)| on.contains(c.1.as_str());
    let now: Vec<&str> = fields.iter().flatten().filter(is).map(|(l, _)| l.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
    let differs = || Verdict::Differs(format!("{ip}: {key} is {} in the saved file", crate::text::list(&now)));
    if is_off(val) {
        return Some(if now.is_empty() { Verdict::Saved } else { differs() });
    }
    // a list is never just "on", but a tick box is
    let all: Vec<&(String, String)> = fields.iter().flatten().copied().collect();
    let wanted = match meant(&all, val) {
        Some(w) => w,
        None if is_on(val) => all.iter().map(|(_, name)| name.as_str()).collect(),
        None => return None,
    };
    let right = |f: &Vec<&(String, String)>| f.iter().filter(is).any(|(_, name)| wanted.contains(name.as_str()));
    Some(if fields.iter().any(right) {
        // two halves of a peripheral can have the same list
        if fields.iter().all(|f| right(f) || !f.iter().any(|c| is(&c))) { Verdict::Saved } else { Verdict::Open }
    } else if !now.is_empty() {
        differs()
    } else if !has(ioc, ip) {
        Verdict::Differs(format!("{ip} is not in the saved file"))
    } else if wanted.iter().all(|name| names.wired.contains(*name)) {
        Verdict::Differs(format!("{ip}: {key} is off in the saved file"))
    } else {
        Verdict::Open
    })
}

/// The lines of the file that these parameters have, or the defaults of those that have none, against the wanted value.
/// `named`: they all stand in one place, so the one that the file has is meant, not one that is shown in its stead.
fn weigh<'a>(hits: &[&'a Param], val: &str, what: &str, named: bool, lines: &dyn Fn(&str) -> Vec<&'a str>, defaults: &dyn Fn(&str) -> Vec<&'a str>) -> Verdict {
    // not one that only repeats another
    let hits: Vec<&Param> = hits.iter().filter(|p| !hits.iter().any(|other| p.default.strip_prefix('=') == Some(&other.key))).copied().collect();
    let choices: Vec<&(String, String)> = hits.iter().flat_map(|p| &p.choices).collect();
    let wanted = meant(&choices, val);
    if hits.is_empty() || wanted.is_none() && !choices.is_empty() && !choices.iter().any(|(_, v)| norm(v) == norm(val)) {
        return Verdict::Open; // the word is on no list, or on it twice
    }
    let is = |v: &str| same_value(v, val) || amount(v).is_some_and(|n| amount(val) == Some(n)) || wanted.as_ref().is_some_and(|w| w.iter().any(|w| norm(w) == norm(v))) || is_on(val) && is_on(v) || is_off(val) && is_off(v);
    let keys: BTreeSet<&str> = hits.iter().map(|p| p.key.as_str()).collect();
    let (there, absent): (Vec<&str>, Vec<&str>) = keys.iter().partition(|k| !lines(k).is_empty());
    let there: Vec<&str> = there.iter().flat_map(|k| lines(k)).collect();
    let good = there.iter().filter(|v| is(v)).count();
    // CubeMX leaves out what is at ST's default
    let defaults: Vec<&str> = absent.iter().flat_map(|k| defaults(k)).collect();
    let not = |v: &str, note: &str| Verdict::Differs(format!("{what} is {}{note} in the saved file", choices.iter().find(|(_, name)| name == v).map_or(v, |(l, _)| l)));
    if there.is_empty() && defaults.is_empty() {
        Verdict::Open
    } else if !there.is_empty() && good == there.len() || there.is_empty() && defaults.iter().all(|d| is(d)) {
        Verdict::Saved
    } else if good > 0 || (there.is_empty() || !named) && defaults.iter().any(|d| d.is_empty() || d.starts_with('=') || is(d)) {
        Verdict::Open // one of several channels, or a default that depends on something
    } else if let Some(v) = there.first() {
        not(v, "")
    } else {
        not(defaults[0], ", ST's default,")
    }
}

/// Something of the parameter table, such as `Prescaler`, `Rank 2 > Channel` or `CH1 > Priority`.
fn of_table(ioc: &Ioc, names: &Names, ip: &str, key: &str, val: &str) -> Verdict {
    if !has(ioc, ip) {
        return Verdict::Differs(format!("{ip} is not in the saved file"));
    }
    let (above, name) = key.rsplit_once('>').unwrap_or(("", key));
    // the endings of the lines of a rank, such as `2#ChannelRegularConversion`: their number is not that of the rank
    let rank: Option<Vec<&str>> = crate::re!(r"(?i)(?:^|>)\s*(?:injected\s+)?rank\s*(\d+)\s*$").captures(above).map(|m| {
        let row = if norm(above).contains("injected") { "InjectedRank" } else { "Rank" };
        ioc.0.iter().filter(|(_, v)| *v == m[1]).filter_map(|(k, _)| k.strip_prefix(ip)?.strip_prefix('.')?.strip_prefix(row)?.strip_prefix('-')).collect()
    });
    let above: Vec<String> = above.split('>').map(norm).filter(|a| !a.is_empty() && !(rank.is_some() && (a.contains("rank") || a.ends_with("conversionmode")))).collect();
    // a heading that stands for one of several channels: the ending of its lines in the file, and their names
    let parts: Vec<&Section> = names.sections.iter().filter(|s| above.contains(&norm(&s.label))).collect();
    let below = |p: &Param| above.iter().all(|a| p.under.iter().any(|u| norm(u) == *a) || parts.iter().any(|s| norm(&s.label) == *a && s.keys.iter().any(|(k, _)| *k == p.key)));
    let in_file = |key: &str, end: &dyn Fn(&str) -> bool| -> Vec<&str> { ioc.0.iter().filter(|(k, _)| k.strip_prefix(ip).and_then(|k| k.strip_prefix('.')?.strip_prefix(key)).is_some_and(end)).map(|(_, v)| v.as_str()).collect() };
    let on = modes_on(ioc, ip);
    let possible = |p: &Param| holds(&p.when, &|a| names.fact_on(ioc, ip, &p.key, a, 2, &on)) != Some(false) || !in_file(&p.key, &|end| end.is_empty() || end.starts_with('-')).is_empty();
    let n = norm(name);
    let bare = |t: &str| norm(t.split('(').next().unwrap_or("")); // as in Runner::param
    let tests: [&dyn Fn(&str) -> bool; 4] = [&|t| norm(t) == n, &|t| bare(t) == n, &|t| norm(t).starts_with(&n), &|t| norm(t).contains(&n)];
    let hits = tests.iter().map(|test| names.params.iter().filter(|p| !p.label.is_empty() && test(&p.label) && below(p) && possible(p)).collect::<Vec<_>>()).find(|h| !h.is_empty()).unwrap_or_default();
    let lines = |key: &str| {
        in_file(key, &|end| match (end.strip_prefix('-'), &rank) {
            (Some(e), Some(ends)) => ends.contains(&e),
            (Some(e), None) => parts.is_empty() || parts.iter().any(|s| s.mode == e),
            (None, rank) => rank.is_none() && end.is_empty(),
        })
    };
    // a default counts only for a channel or a rank that is there
    let is_there = match &rank {
        Some(ends) => !ends.is_empty(),
        // the tab of a GPDMA channel (may only have VP_*_VS_*CHn.Mode when all parameters are at ST's default)
        None if above.iter().any(|a| crate::re!(r"^ch\d+$").is_match(a)) && ip.contains("DMA") => {
            on.iter().any(|m| above.iter().any(|a| m.to_lowercase().ends_with(&format!("dma{a}"))))
                || ioc.0.iter().filter_map(|(k, _)| k.strip_prefix(ip)).any(|k| k.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| above.iter().any(|a| w.to_lowercase().ends_with(&format!("dma{a}")))))
        }
        None => parts.is_empty() || parts.iter().any(|s| on.contains(s.mode.as_str())),
    };
    // a mode can allow other values only than the default, such as 'Indirect' for an input that takes the pin of the next one
    let defaults = |k: &str| -> Vec<&str> {
        let plain = names.defaults_on(ioc, ip, k, 2, &on);
        let modes = names.sections.iter().filter(|s| on.contains(s.mode.as_str()) && (parts.is_empty() || parts.iter().any(|p| p.mode == s.mode)));
        let own: Vec<&Vec<String>> = modes.flat_map(|s| &s.keys).filter(|(key, _)| key == k).map(|(_, only)| only).collect();
        let fits = |only: &Vec<String>| only.is_empty() || plain.iter().any(|d| only.iter().any(|o| o == d));
        let other: Vec<&str> = own.iter().filter(|o| !fits(o)).flat_map(|o| o.iter().map(String::as_str)).collect();
        if own.is_empty() || own.iter().any(|o| fits(o)) { [plain, other].concat() } else { other }
    };
    weigh(&hits, val, &format!("{ip}: {key}"), rank.is_some() || !parts.is_empty(), &lines, &|k| if is_there { defaults(k) } else { vec![] })
}

/// `16`, `0x10` or `17-1`: CubeMX keeps a number as it was typed.
fn amount(text: &str) -> Option<f64> {
    let one = |t: &str| t.trim().strip_prefix("0x").or(t.trim().strip_prefix("0X")).map_or_else(|| t.trim().parse().ok(), |h| i64::from_str_radix(h, 16).ok().map(|n| n as f64));
    one(text).or_else(|| {
        let at = text.rfind(['+', '-']).filter(|i| *i > 0)?;
        let (a, b) = (one(&text[..at])?, one(&text[at + 1..])?);
        Some(if text.as_bytes()[at] == b'-' { a - b } else { a + b })
    })
}

/// An option of a pin, by the column of the GPIO table.
fn of_pin(ioc: &Ioc, dict: &Dictionary, pin: &str, key: &str, val: &str) -> Verdict {
    let (col, val) = gpio_words(key, val);
    if col == "User Label" {
        return Verdict::Saved; // not_in_file has looked at it
    }
    let what = format!("{pin}: {key}");
    if norm(key) == "context" {
        return on_side(&what, &[pin_line(ioc, pin, "PinAttribute")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>(), &val);
    }
    let signal = pin_line(ioc, pin, "Signal");
    if norm(&col) == "gpiomode" && ["GPIO_Input", "GPIO_Analog"].contains(&signal) {
        return if norm(&val).starts_with(&norm(&signal[5..])) { Verdict::Saved } else { Verdict::Open }; // it has one choice only
    }
    let kind = if signal.contains("GPXTI") || signal.starts_with("GPIO_EXTI") { "GPIO_ModeDefaultEXTI" } else { "GPIO_ModeDefaultOutputPP" };
    // ST has more versions, for the pins of peripherals
    let own = |p: &&Param| !(signal.starts_with("GP") && (p.key.contains("GPIO_Mode") && p.key != kind || ["GPIO_PuPdOD", "GPIO_Pu", "GPIO_Speed_High_Default"].contains(&p.key.as_str())));
    let Some((names, _)) = dict.of("GPIO") else { return Verdict::Open };
    let mut hits: Vec<&Param> = names.params.iter().filter(|p| !p.label.is_empty() && norm(&p.label) == norm(&col)).filter(own).collect();
    // Only narrow by RefSignal IOMode when the .ioc omits the parameter (to identify ST's default without hiding explicit lines).
    let absent = hits.iter().all(|p| pin_line(ioc, pin, &p.key).is_empty());
    let io_sections: Vec<&Section> = if !absent || signal.starts_with("GP") {
        vec![]
    } else {
        let clean = signal.strip_prefix("S_").unwrap_or(signal);
        let io = clean.split_once('_').and_then(|(ip, sig)| dict.of(ip).and_then(|(n, _)| n.signals.get(sig).cloned()));
        io.map(|m| m.split(',').map(str::trim).flat_map(|mode| names.sections.iter().filter(move |s| s.mode == mode)).collect()).unwrap_or_default()
    };
    if !io_sections.is_empty() {
        let matched: Vec<&Param> = hits.iter().copied().filter(|p| io_sections.iter().any(|s| s.keys.iter().any(|(k, _)| k == &p.key))).collect();
        if !matched.is_empty() {
            hits = matched;
        }
    }
    let defaults = |k: &str| -> Vec<&str> {
        let plain = names.defaults(ioc, "GPIO", k, 2);
        if io_sections.is_empty() {
            return plain;
        }
        let own: Vec<&Vec<String>> = io_sections.iter().flat_map(|s| &s.keys).filter(|(key, _)| key == k).map(|(_, only)| only).collect();
        let fits = |only: &Vec<String>| only.is_empty() || plain.iter().any(|d| only.iter().any(|o| o == d));
        let other: Vec<&str> = own.iter().filter(|o| !fits(o)).flat_map(|o| o.iter().map(String::as_str)).collect();
        if own.is_empty() || own.iter().any(|o| fits(o)) { [plain, other].concat() } else { other }
    };
    weigh(&hits, &val, &what, true, &|k| Some(pin_line(ioc, pin, k)).filter(|v| !v.is_empty()).into_iter().collect(), &defaults)
}

/// An option of a DMA request on a chip with DMA streams or channels: the file always has them all.
fn of_dma(ioc: &Ioc, names: Option<&Names>, request: &str, key: &str, val: &str) -> Verdict {
    let known = match norm(key).as_str() {
        // the screen has other names for these than ST's files
        "peripheraldatawidth" => "PeriphDataAlignment",
        "memorydatawidth" => "MemDataAlignment",
        "threshold" => "FIFOThreshold",
        "peripheralburstsize" => "PeriphBurst",
        "memoryburstsize" => "MemBurst",
        _ => key,
    };
    let hits: Vec<&Param> = names.iter().flat_map(|n| &n.params).filter(|p| !p.label.is_empty() && [&p.label, &p.key].iter().any(|t| norm(t) == norm(known))).collect();
    let line = |k: &str| -> Vec<&str> { ioc.0.iter().filter(|(l, _)| l.strip_prefix("Dma.").and_then(|l| l.strip_suffix(k)?.strip_suffix('.')?.rsplit_once('.')).is_some_and(|(r, _)| norm(r) == norm(request))).map(|(_, v)| v.as_str()).collect() };
    weigh(&hits, val, &format!("dma {request}: {key}"), true, &line, &|_| vec![""])
}

/// An option of a task or queue: `name,24,512,StartTask,...`.
fn of_rtos(ioc: &Ioc, step: &Step, key: &str, val: &str) -> Verdict {
    let all = ioc.0.iter().filter(|(k, _)| k.starts_with("FREERTOS.")).flat_map(|(_, v)| v.split(';')).map(|e| e.split(',').collect::<Vec<_>>());
    let Some(have) = all.into_iter().find(|e| e.len() > 2 && e[0] == step.name()) else { return Verdict::Open };
    let levels = [("idle", "1"), ("low", "8"), ("belownormal", "16"), ("normal", "24"), ("abovenormal", "32"), ("high", "40"), ("realtime", "48")];
    let (now, want) = match (norm(key).as_str(), step.kind.as_str()) {
        ("priority", "task") => {
            let named = |n: &str| levels.iter().find(|(_, number)| *number == n).map(|(name, _)| *name);
            let word = norm(val);
            let Some(now) = named(have[1]) else { return Verdict::Open }; // the older interface counts in another way
            (now, word.strip_prefix("ospriority").unwrap_or(&word).to_string())
        }
        ("stack", "task") => (have[2], val.into()),
        ("entry", "task") => (have.get(3).copied().unwrap_or(""), val.into()),
        ("size" | "items", "queue") => (have[1], val.into()),
        ("item" | "type", "queue") => (have[2], val.into()),
        _ => return Verdict::Open,
    };
    if same_value(now, &want) { Verdict::Saved } else { Verdict::Differs(format!("{} {}: {key} is {now} in the saved file", step.kind, step.name())) }
}

/// The sources of a clock line; its frequencies are looked at in `not_in_file`.
fn of_clock(ioc: &Ioc, key: &str, val: &str) -> Verdict {
    let (line, want) = match norm(key).as_str() {
        "hclk" | "sysclk" => return Verdict::Saved,
        "hse" => ("RCC.HSE_VALUE", mhz(val).parse::<f64>().map(|v| (v * 1e6).to_string()).unwrap_or_default()),
        "pll" | "pllsource" => ("RCC.PLLSourceVirtual", val.to_uppercase()),
        "source" | "sysclksource" => ("RCC.SYSCLKSource", if norm(val).starts_with("pll") { "PLLCLK".into() } else { val.to_uppercase() }),
        "rtc" => ("RCC.RTCClockSelection", val.to_uppercase()),
        other => {
            let want = norm(val);
            let want = want.strip_prefix("rcc").unwrap_or(&want);
            fn canon(s: &str) -> &str {
                if s == "ck48" { "clk48" } else { s }
            }
            // PLL<n><letter>, PLL<n> and PLL (no number means 1) agree with each other, e.g. PLLQ with RCC_FDCANCLKSOURCE_PLL.
            fn pll_spec(s: &str) -> Option<(u8, Option<char>)> {
                let rest = s.strip_prefix("pll")?;
                let rest = rest.strip_suffix("clk").unwrap_or(rest);
                let (num, tail) = match rest.as_bytes().first() {
                    Some(b @ b'1'..=b'9') => (*b - b'0', &rest[1..]),
                    _ => (1, rest),
                };
                match tail.as_bytes() {
                    [] => Some((num, None)),
                    [ch @ b'a'..=b'z'] => Some((num, Some(*ch as char))),
                    _ => None,
                }
            }
            const PLAIN: &[&str] = &["hse", "hsi", "hsi48", "msi", "msik", "lse", "lsi", "csi", "sysclk"];
            let matches = |k: &str| {
                let Some(rest) = k.strip_prefix("RCC.") else { return false };
                let low = rest.to_lowercase();
                if low.ends_with("arg") || low.ends_with("string") {
                    return false;
                }
                let Some(base) = low.strip_suffix("clockselectionvirtual").or_else(|| low.strip_suffix("clockselection")) else { return false };
                let base = norm(base);
                let (a, b) = (canon(&base), canon(other));
                a == b || a.strip_suffix('1') == Some(b) || b.strip_suffix('1') == Some(a)
            };
            fn source_of(now: &str) -> &str {
                now.split_once("CLKSOURCE_")
                    .or_else(|| now.split_once("CLKSELECTION_"))
                    .map(|(_, s)| s)
                    .or_else(|| now.rsplit('_').next())
                    .unwrap_or(now)
            }
            let Some((_, now)) = ioc.0.iter().find(|(k, _)| matches(k)) else { return Verdict::Open };
            if want.is_empty() {
                return Verdict::Open;
            }
            let src = source_of(now);
            let got = norm(src);
            if norm(now) == want || got == want {
                return Verdict::Saved;
            }
            if let (Some((na, la)), Some((nb, lb))) = (pll_spec(want), pll_spec(&got))
                && na == nb
                && (la.is_none() || lb.is_none() || la == lb)
            {
                return Verdict::Saved;
            }
            if PLAIN.contains(&want) && PLAIN.contains(&got.as_str()) {
                return Verdict::Differs(format!("{key} is {src} in the saved file"));
            }
            return Verdict::Open;
        }
    };
    match ioc.get(line) {
        Some(now) if !want.is_empty() && (now == want || now.rsplit('_').next() == Some(&want)) => Verdict::Saved,
        Some(now) if crate::re!(r"^(\d+|HSE|HSI|MSI|LSE|LSI|CSI|PLLCLK)$").is_match(&want) => Verdict::Differs(format!("{key} is {} in the saved file", now.rsplit('_').next().unwrap_or(now))),
        _ => Verdict::Open,
    }
}

/// Is `val` (secure, non-secure, M7, M4) one of the sides that the file names, such as `M33NS`?
fn on_side(what: &str, sides: &[&str], val: &str) -> Verdict {
    let flat: String = val.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let side = match flat.trim_start_matches("cortex") {
        "s" | "secure" | "m33s" | "m33secure" => "S",
        "ns" | "nonsecure" | "m33ns" | "m33nonsecure" => "NS",
        "m7" => "M7",
        "m4" => "M4",
        _ => return Verdict::Open,
    };
    let is = |s: &&str| s.ends_with(side) && !(side == "S" && s.ends_with("NS"));
    match sides {
        [] => Verdict::Open,
        _ if sides.iter().any(is) => Verdict::Saved,
        _ => Verdict::Differs(format!("{what} is {} in the saved file", sides.join(" and "))),
    }
}

/// The peripherals of a chip with the file of ST that has their names, and how to get the names of such a file.
pub struct Dictionary<'a> {
    ips: Vec<(String, String)>,
    read: &'a dyn Fn(&str) -> Option<Rc<Names>>,
}

impl<'a> Dictionary<'a> {
    /// The names of a peripheral, and its own name as ST writes it.
    fn of(&self, ip: &str) -> Option<(Rc<Names>, &str)> {
        let (name, file) = self.ips.iter().find(|(n, _)| n.eq_ignore_ascii_case(ip))?;
        (self.read)(file).map(|names| (names, name.as_str()))
    }

    /// Do these two lines set two things that have one name?
    fn apart(&self, a: &Step, b: &Step) -> bool {
        let (Some((key, x)), Some((_, y))) = (a.opts.first(), b.opts.first()) else { return false };
        norm(x) != norm(y) && self.of(&a.target).is_some_and(|(names, _)| names.apart(key, x, y))
    }

    /// One line of a plan, as `single` gives it, compared with the saved file.
    fn verdict(&self, ioc: &Ioc, step: &Step, irqs: &[(String, String)]) -> Verdict {
        let why = not_in_file(ioc, step, irqs);
        if !why.is_empty() {
            return Verdict::Differs(why);
        }
        let mut all: Vec<Verdict> = vec![];
        for (key, val) in &step.opts {
            all.push(match step.kind.as_str() {
                "set" => {
                    let now = self.setting(ioc, &step.target, key, val);
                    // a learned rule that did not hold was dropped for what the plan says
                    let was = step.learned.iter().find(|l| now != Verdict::Saved && (&l.key, &l.val) == (key, val));
                    was.map(|l| self.setting(ioc, &step.target, &l.was_key, &l.was_val)).filter(|v| *v == Verdict::Saved).unwrap_or(now)
                }
                "pin" => of_pin(ioc, self, &step.name().to_uppercase(), key, val),
                "task" | "queue" => of_rtos(ioc, step, key, val),
                "clock" => of_clock(ioc, key, val),
                "new" if norm(key) == "trustzone" => match ioc.text("Mcu.ContextProject") {
                    now @ ("TrustZoneEnabled" | "TrustZoneDisabled") if is_on(val) || is_off(val) => {
                        if is_on(val) == (now == "TrustZoneEnabled") { Verdict::Saved } else { Verdict::Differs(format!("the saved file says {now}")) }
                    }
                    _ => Verdict::Open,
                },
                "irq" if norm(key) == "priority" && !irqs.is_empty() => Verdict::Saved,
                _ => Verdict::Open,
            });
        }
        if step.kind == "dma" {
            all = match gpdma_of(ioc, step.name()) {
                Some((ip, n)) => {
                    let mut all: Vec<Verdict> = gpdma_settings(step).iter().map(|(key, val)| self.setting(ioc, &ip, &format!("CH{n} > {key}"), val)).collect();
                    all.extend(step.opt("context").map(|c| self.setting(ioc, &ip, "context", c)));
                    all
                }
                None => dma_settings(step).iter().map(|(key, val)| of_dma(ioc, self.of("DMA").map(|(n, _)| n).as_deref(), step.name(), key, val)).collect(),
            };
        }
        if step.kind == "irq" && (irqs.is_empty() || is_off(step.func())) {
            return Verdict::Open;
        }
        let bad = all.iter().position(|v| matches!(v, Verdict::Differs(_)));
        bad.map(|i| all.swap_remove(i)).unwrap_or(if all.contains(&Verdict::Open) { Verdict::Open } else { Verdict::Saved })
    }

    fn setting(&self, ioc: &Ioc, ip: &str, key: &str, val: &str) -> Verdict {
        let mut ip = ip;
        // H7, U5 and others have it on a page of its own
        if norm(ip) == "sys" && norm(key) == "debug" && self.ips.iter().any(|(n, _)| n == "DEBUG") {
            ip = "DEBUG";
        }
        let Some((names, ip)) = self.of(ip) else { return Verdict::Open };
        if norm(key) == "context" {
            let sides = ioc.0.iter().filter(|(_, v)| v.split(',').any(|x| x.split(':').next() == Some(ip))).filter_map(|(k, _)| k.strip_prefix("Cortex")?.strip_suffix(".IPs"));
            return on_side(&format!("{ip}: context"), &sides.collect::<Vec<_>>(), val);
        }
        let only_mode = key.to_lowercase().starts_with("mode >");
        let key = if only_mode { key[6..].trim() } else { key };
        let mode = of_mode(ioc, &names, ip, key, val);
        mode.unwrap_or_else(|| if only_mode { Verdict::Open } else { of_table(ioc, &names, ip, key, val) })
    }

    /// The value that is in force when the file does not name it, if that is sure.
    fn default_of(&self, ioc: &Ioc, ip: &str, key: &str) -> Option<String> {
        match self.of(ip)?.0.defaults(ioc, ip, key, 2)[..] {
            [one] if !one.is_empty() && !one.starts_with('=') => Some(one.into()),
            _ => None,
        }
    }
}

/// What the answers say about this comparison.
pub const NOTE: &str = "Each line was compared with the saved file on the disk; what CubeMX leaves out there is at ST's default.";
pub const OPEN: &str = " The file does not tell about the lines under not_verified.";

/// Do something with the names that ST's files give for the chip of a project. Without CubeMX there are none.
pub fn by_chip<W: World, T>(w: Option<&W>, ioc: &Ioc, job: impl FnOnce(&[(String, String)], &Dictionary) -> T) -> T {
    let chip = w.and_then(|w| w.chip(ioc.text("Mcu.UserName")).ok()).unwrap_or_default();
    job(&chip.irqs, &Dictionary { ips: chip.ips, read: &|file| w.and_then(|w| w.names(file)) })
}

/// Each line of a plan compared with the saved file, one for each setting. `irqs` as in `not_in_file`.
pub fn compare(ioc: &Ioc, steps: &[Step], irqs: &[(String, String)], names: &Dictionary) -> Vec<(Step, Verdict)> {
    let all = single(steps, names);
    let by_hand = all.iter().any(|s| s.kind == "irq" && is_off(s.func()) && s.name().to_uppercase().contains("DMA"));
    let judge = |s: &Step| match names.verdict(ioc, s, irqs) {
        Verdict::Saved | Verdict::Open if s.kind == "dma" && !by_hand && no_interrupt(ioc, s.name()) => Verdict::Differs(format!("the interrupt of the DMA channel of {} is not on in the saved file", s.name())),
        v => v,
    };
    all.iter().map(|s| (s.clone(), judge(s))).collect()
}

/// The GPDMA and the channel that has this request: `("GPDMA1", "4")`.
fn gpdma_of(ioc: &Ioc, request: &str) -> Option<(String, String)> {
    gpdma_channel(ioc, request)
}

/// A dma line turns the interrupt on too; other chips than those with GPDMA do that by themselves.
fn no_interrupt(ioc: &Ioc, request: &str) -> bool {
    gpdma_of(ioc, request).is_some_and(|(ip, n)| !ioc.0.iter().any(|(k, v)| k.starts_with("NVIC") && k.ends_with(&format!(".{ip}_Channel{n}_IRQn")) && v.starts_with("true")))
}

/// What a line is about: the setting of a peripheral or a pin, or else the thing itself.
pub fn about(s: &Step) -> String {
    match s.opts.first() {
        Some((k, _)) if s.kind == "set" => format!("{}: {k}", s.target),
        Some((k, _)) if s.kind == "pin" => format!("pin {}: {k}", s.name()),
        _ => format!("{} {}", s.kind, s.name()).trim().into(), // a clock line has no name
    }
}

/// Of two lines for the same thing the last one counts.
pub fn single(steps: &[Step], names: &Dictionary) -> Vec<Step> {
    let mut out: Vec<Step> = vec![];
    let same = |a: &Step, b: &Step| a.kind == b.kind && norm(&about(a)) == norm(&about(b)) && !(a.kind == "set" && names.apart(a, b));
    for line in each(steps) {
        out.retain(|o| !same(o, &line));
        out.push(line);
    }
    out
}

/// Each setting of a plan as a line of its own.
pub fn each(steps: &[Step]) -> Vec<Step> {
    let mut out: Vec<Step> = vec![];
    for s in steps.iter().filter(|s| ["new", "pin", "set", "irq", "dma", "task", "queue", "clock", "toolchain"].contains(&s.kind.as_str())) {
        let gpio = s.func().is_empty() || ["gpio", "input", "output", "analog", "exti"].iter().any(|f| norm(s.func()).starts_with(f));
        let own = |(i, (k, v)): (usize, &(String, String))| Step {
            id: s.id + i as u64,
            line: if s.kind == "set" { format!("{}: {k}={v}", s.target) } else { format!("pin {}; {k}={v}", s.name()) },
            target: if s.kind == "set" { s.target.clone() } else { s.name().into() },
            opts: vec![(k.clone(), v.clone())],
            learned: s.learned.iter().filter(|l| (&l.key, &l.val) == (k, v)).cloned().collect(),
            ..s.clone()
        };
        let mut lines: Vec<Step> = match s.kind.as_str() {
            "set" => s.opts.iter().enumerate().map(own).collect(),
            // the pin of a peripheral has the context of the peripheral
            "pin" => s.opts.iter().enumerate().filter(|(_, (k, _))| gpio || norm(k) != "context").map(own).collect(),
            _ => vec![s.clone()],
        };
        if s.kind == "pin" && !s.func().is_empty() {
            lines.insert(0, Step { line: format!("pin {}", s.target), opts: vec![], ..s.clone() });
        }
        out.extend(lines);
    }
    out
}

// ---- real rates -----------------------------------------------------------------------------------------

fn number(ioc: &Ioc, key: &str) -> Option<f64> {
    ioc.get(key)?.trim().parse().ok()
}

/// `10 Mbit/s`, `57.6 kHz`, `419948 baud`.
fn say(value: f64, unit: &str) -> String {
    let (v, by) = if value >= 1e6 { (value / 1e6, "M") } else if value >= 1e4 { (value / 1e3, "k") } else { (value, "") };
    let text = format!("{v:.3}");
    format!("{} {by}{unit}", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The clock that a peripheral gets. Some chips have one for each, some for a group (`USART234578`), and the others
/// give them the clock of their bus.
fn clock_of(ioc: &Ioc, ip: &str) -> Option<f64> {
    let digits = ip.trim_start_matches(|c: char| !c.is_ascii_digit());
    let (kind, n) = (&ip[..ip.len() - digits.len()], digits.parse::<u32>().ok()?);
    if let Some(own) = number(ioc, &format!("RCC.{ip}Freq_Value")) {
        return Some(own);
    }
    let of = |keys: &[&str]| keys.iter().find_map(|k| number(ioc, &format!("RCC.{k}")));
    if kind == "TIM" {
        let second = [1, 8, 9, 10, 11, 15, 16, 17, 19, 20, 21, 22].contains(&n);
        let buses: &[(&str, &str)] = if second { &[("2", "Tim1OutputFreq_Value"), ("1", ""), ("", "")] } else { &[("1", "Tim2OutputFreq_Value"), ("", "")] };
        return buses.iter().find_map(|(bus, h7)| of(&[&format!("APB{bus}TimFreq_Value"), h7]).map(|noted| timer_clock(ioc, bus, noted)))?;
    }
    let group = if kind == "UART" { "USART" } else { kind };
    let shared = |k: &str| k.strip_prefix("RCC.")?.strip_prefix(group)?.strip_suffix("Freq_Value").filter(|d| d.len() > 1 && d.bytes().all(|b| b.is_ascii_digit()) && d.contains(digits)).map(|_| ());
    if let Some((_, v)) = ioc.0.iter().find(|(k, _)| digits.len() == 1 && shared(k).is_some()) {
        return v.parse().ok();
    }
    let second = match kind {
        "SPI" => [1, 4, 5, 6].contains(&n),
        "USART" => [1, 6].contains(&n),
        "UART" => [9, 10].contains(&n),
        _ => false,
    };
    of(if second { &["APB2Freq_Value", "APB1Freq_Value", "APBFreq_Value"] } else { &["APB1Freq_Value", "APBFreq_Value"] })
}

/// A timer runs as fast as its bus, or twice as fast when the clock of the bus is divided. CubeMX sometimes saves an old
/// number for it, so that number counts only when it fits.
fn timer_clock(ioc: &Ioc, bus: &str, noted: f64) -> Option<f64> {
    let speed = number(ioc, &format!("RCC.APB{bus}Freq_Value"))?;
    let divider = ioc.get(&format!("RCC.APB{bus}CLKDivider")).or_else(|| ioc.get(&format!("RCC.D2PPRE{bus}")));
    let real = if divider.is_none_or(|d| d.ends_with("DIV1")) { speed } else { 2.0 * speed };
    let same = |a: f64| (a - noted).abs() < 2.0;
    let faster = crate::re!(r"_(ACTIVATED|ENABLE)$").is_match(ioc.text("RCC.RCC_TIM_PRescaler_Selection")); // up to four times
    if same(real) || faster || divider.is_none() && same(2.0 * speed) {
        Some(noted)
    } else {
        divider.filter(|d| d.contains("HCLK") && ioc.text("Mcu.Family") != "STM32H7").map(|_| real)
    }
}

/// A bus whose clock does not fit the one before it and the divider in between. CubeMX works in the background, and now
/// and then it saves the number of a moment ago, and with it wrong baud rates and I2C timings.
pub fn old_clock(ioc: &Ioc) -> Option<String> {
    if ["STM32WB", "STM32MP1"].contains(&ioc.text("Mcu.Family")) {
        return None; // their buses hang on other clocks
    }
    let by = |names: &[&str]| -> Option<f64> { names.iter().find_map(|n| ioc.get(&format!("RCC.{n}"))).map_or(Some(1.0), |v| v.rsplit_once("DIV")?.1.parse().ok()) };
    let buses: [(&str, &str, &[&str]); 5] = [
        ("HCLKFreq_Value", "SYSCLKFreq_VALUE", &["AHBCLKDivider", "HPRE", "BMPRE"]),
        ("AHBFreq_Value", "HCLKFreq_Value", &[]),
        ("APB1Freq_Value", "HCLKFreq_Value", &["APB1CLKDivider", "D2PPRE1", "CDPPRE1", "PPRE1"]),
        ("APB2Freq_Value", "HCLKFreq_Value", &["APB2CLKDivider", "D2PPRE2", "CDPPRE2", "PPRE2"]),
        ("APB3Freq_Value", "HCLKFreq_Value", &["APB3CLKDivider", "D1PPRE", "CDPPRE"]),
    ];
    buses.iter().find_map(|(bus, from, dividers)| {
        let (now, above) = (number(ioc, &format!("RCC.{bus}"))?, number(ioc, &format!("RCC.{from}"))?);
        let right = above / by(dividers)? / if *bus == "HCLKFreq_Value" { by(&["D1CPRE", "CDCPRE", "CPRE"])? } else { 1.0 };
        let name = |key: &str| key.split("Freq").next().unwrap_or(key).to_string();
        ((now - right).abs() > 2.0).then(|| format!("{} is {} in the saved file, but with {} at {} it has to be {}", name(bus), say(now, "Hz"), name(from), say(above, "Hz"), say(right, "Hz")))
    })
}

/// The peripherals of the project whose name has this form.
fn all_of<'a>(ioc: &'a Ioc, form: &regex::Regex) -> Vec<&'a str> {
    let mut all: Vec<&str> = ioc.0.iter().filter(|(k, v)| k.starts_with("Mcu.IP") && form.is_match(v)).map(|(_, v)| v.as_str()).collect();
    all.sort_by_key(|n| (n.trim_end_matches(|c: char| c.is_ascii_digit()).to_string(), n.len(), n.to_string()));
    all
}

/// Bits per second of an SPI that gives the clock itself: by its clock and divider, and as CubeMX noted it.
fn spi(ioc: &Ioc, ip: &str) -> Option<(u32, f64, Option<f64>)> {
    if !ioc.text(&format!("{ip}.Mode")).ends_with("MASTER") || ioc.text(&format!("{ip}.VirtualType")).contains("I2S") {
        return None;
    }
    let by: u32 = ioc.get(&format!("{ip}.BaudRatePrescaler")).map_or(Some(2), |p| p.rsplit('_').next()?.parse().ok())?;
    let noted = ioc.get(&format!("{ip}.CalculateBaudRate")).and_then(|t| {
        let (n, unit) = t.trim().split_once(' ')?;
        let by = if unit.starts_with('M') { 1e6 } else if unit.starts_with('K') { 1e3 } else { 1.0 };
        Some(n.parse::<f64>().ok()? * by)
    });
    Some((by, clock_of(ioc, ip)? / by as f64, noted))
}

/// The baud rate that the divider really gives, what was asked for, and whether the chip can do it at all. The divider
/// is rounded as the HAL does it.
fn uart(ioc: &Ioc, ip: &str, default: Option<String>) -> Option<(f64, f64, bool)> {
    let asked = ioc.get(&format!("{ip}.BaudRate")).map(String::from).or(default)?.trim().parse::<f64>().ok().filter(|b| *b > 0.0)?;
    let by = |key: &str| ioc.get(&format!("{ip}.{key}")).unwrap_or("1").rsplit("DIV").next().and_then(|d| d.parse::<f64>().ok());
    let clock = clock_of(ioc, ip)? / by("ClockPrescaler")?;
    let small = ip.starts_with("LP");
    let eight = !small && ioc.text(&format!("{ip}.OverSampling")).ends_with("_8");
    let nearest = |steps: f64| ((clock * steps + (asked / 2.0).floor()) / asked).floor();
    let divider = if small {
        nearest(256.0)
    } else if ["STM32F1", "STM32F2", "STM32F4", "STM32L1"].contains(&ioc.text("Mcu.Family")) {
        let (parts, by) = if eight { (8.0, 2.0) } else { (16.0, 4.0) };
        let hundredths = (clock * 25.0 / (by * asked)).floor();
        let whole = (hundredths / 100.0).floor();
        whole * parts + (((hundredths - whole * 100.0) * parts + 50.0) / 100.0).floor()
    } else if eight {
        (nearest(2.0) / 2.0).floor() // the register has no place for the last bit
    } else {
        nearest(1.0)
    };
    let (low, high) = if small { (768.0, 1048575.0) } else if eight { (8.0, 32767.0) } else { (16.0, 65535.0) };
    Some((clock * if small { 256.0 } else { 1.0 } / divider.max(1.0), asked, (low..=high).contains(&divider)))
}

/// The clock of an I2C that is set by its speed, as the HAL divides it, and the speed that was asked for. The newer
/// ones have a timing register, and their speed depends on the board as well.
fn i2c(ioc: &Ioc, ip: &str) -> Option<(f64, f64)> {
    if !["STM32F1", "STM32F2", "STM32F4", "STM32L1"].contains(&ioc.text("Mcu.Family")) {
        return None;
    }
    let default = if ioc.text(&format!("{ip}.I2C_Mode")) == "I2C_Fast" { 400e3 } else { 100e3 };
    let (clock, asked) = (number(ioc, "RCC.APB1Freq_Value")?, ioc.get(&format!("{ip}.ClockSpeed")).map_or(Some(default), |s| s.trim().parse().ok())?);
    let (parts, least) = if asked <= 100e3 { (2.0, 4.0) } else if ioc.text(&format!("{ip}.DutyCycle")).ends_with("16_9") { (25.0, 1.0) } else { (3.0, 1.0) };
    let divider = f64::max(((clock - 1.0) / (asked * parts)).floor() + 1.0, least);
    Some((clock / (divider * parts), asked))
}

/// The bits of a CAN: clock, prescaler, time quanta in a bit, and how many of them pass before the bit is sampled.
struct Bits(f64, f64, f64, f64);

impl Bits {
    fn rate(&self) -> f64 {
        self.0 / (self.1 * self.2)
    }

    fn say(&self) -> String {
        format!("{} (sample point {}%)", say(self.rate(), "bit/s"), (self.3 / self.2 * 1000.0).round() / 10.0)
    }

    fn sum(&self, line: &str) -> String {
        format!("The rate is clock / (prescaler * (1 + time segment 1 + time segment 2)), here {} / ({} * {}): set {line}=... or the time segments", say(self.0, "Hz"), self.1, self.2)
    }
}

/// The bits of a CAN, and those of its data phase when it has a rate of its own. What the file leaves out is at ST's
/// default. CubeMX notes a rate as well, but often the one from before the clock changed. Its number of time quanta does
/// not depend on the clock: older versions had other defaults, and then it does not fit.
fn can(ioc: &Ioc, ip: &str) -> Result<(Bits, Option<Bits>), &'static str> {
    let value = |key: &str, default: u32| -> Result<f64, &'static str> {
        let Some(v) = ioc.get(&format!("{ip}.{key}")) else { return Ok(default.into()) };
        // CAN_BS1_13TQ is 13, but MY_PRESCALER_1 may be any number
        let n = v.strip_prefix(&format!("CAN_{key}_")).and_then(|n| n.strip_suffix("TQ")).unwrap_or(v);
        n.parse::<u32>().ok().filter(|n| *n > 0).map(f64::from).ok_or("its bit timing is not given in plain numbers")
    };
    let bits = |clock: f64, [prescaler, one, two]: [&str; 3], default: [u32; 2]| -> Result<Bits, &'static str> {
        let before = 1.0 + value(one, default[1])?;
        Ok(Bits(clock, value(prescaler, default[0])?, before + value(two, default[1])?, before))
    };
    let fits = |bits: Bits, end: &str| {
        let key = |what: &str| format!("{ip}.Calculate{what}{end}");
        let noted = |what: &str| number(ioc, &key(what)).filter(|n| *n > 0.0);
        let bit = noted("TimeBit").or((end == "Nominal" && ioc.get(&key("TimeBit")).is_none()).then_some(1000.0)); // ST's default is left out
        let other = bit.zip(noted("TimeQuantum")).is_some_and(|(bit, one)| (bit / one - bits.2).abs() > 0.5);
        if other { Err("CubeMX noted another bit timing. An older version, with other defaults, may have saved the file") } else { Ok(bits) }
    };
    let clock = |keys: [&str; 2]| keys.iter().find_map(|k| number(ioc, &format!("RCC.{k}Freq_Value"))).filter(|c| *c >= 1.0).ok_or("the file does not give its clock");
    if !ip.starts_with("FD") {
        return Ok((fits(bits(clock(["APB1", "APB"])?, ["Prescaler", "BS1", "BS2"], [16, 1])?, "")?, None));
    }
    // the calibration unit and the divider are there once, for all FDCANs of the chip
    let (all, family) = (all_of(ioc, crate::re!(r"^FDCAN\d+$")), ioc.text("Mcu.Family"));
    if all.iter().any(|i| ["ClockCalibration", "ClockCalibrationCCU"].iter().any(|k| ioc.text(&format!("{i}.{k}")) == "ENABLE")) {
        return Err("the clock calibration unit is on");
    }
    let divider = |i: &str| ioc.get(&format!("{i}.ClockDivider")).unwrap_or("DIV1").rsplit("DIV").next().and_then(|d| d.parse::<u32>().ok()).filter(|d| *d > 0);
    // on these only FDCAN1 sets it
    let first = ["STM32G0", "STM32G4"].contains(&family) && all.contains(&"FDCAN1");
    let own = divider(if first { "FDCAN1" } else { ip }).ok_or("its clock divider is not a plain number")?;
    if !first && all.iter().any(|i| divider(i) != Some(own)) {
        return Err("the FDCANs have different clock dividers, but the chip has one for all of them");
    }
    let clock = clock([ip, "FDCAN"])? / f64::from(own);
    let segment = if family.starts_with("STM32MP") || family == "STM32N6" { 2 } else { 1 };
    let nominal = fits(bits(clock, ["NominalPrescaler", "NominalTimeSeg1", "NominalTimeSeg2"], [16, segment])?, "Nominal")?;
    let switched = ioc.text(&format!("{ip}.FrameFormat")).ends_with("FD_BRS");
    Ok((nominal, if switched { Some(bits(clock, ["DataPrescaler", "DataTimeSeg1", "DataTimeSeg2"], [1, 1])?) } else { None }))
}

/// What a timer with PWM channels gives, or why that is not known.
fn pwm(ioc: &Ioc, ip: &str, default: &dyn Fn(&str) -> Option<String>) -> Option<Result<String, String>> {
    let own = |k: &'_ str| k.strip_prefix(ip).and_then(|k| k.strip_prefix('.')).map(String::from);
    let channels: Vec<String> = ioc.0.iter().filter_map(|(k, _)| own(k)?.strip_prefix("Channel-PWM Generation").map(String::from)).collect();
    if channels.is_empty() {
        return None;
    }
    let other = |m: &&&str| m.contains("ClockSource") || m.contains("TriggerSource") || m.contains("Clock Mode") || m.contains("OPM") || m.contains("One_Pulse");
    if let Some(m) = modes_on(ioc, ip).iter().find(other) {
        return Some(Err(format!("it does not run freely ({m})")));
    }
    let value = |keys: &[&str]| keys.iter().find_map(|k| ioc.get(&format!("{ip}.{k}")).map(String::from)).or_else(|| keys.iter().find_map(|k| default(k)));
    let Some(clock) = clock_of(ioc, ip) else { return Some(Err("the file does not name its clock".into())) };
    let (prescaler, period, mode) = (value(&["Prescaler"]), value(&["PeriodNoDither", "Period"]), value(&["CounterMode"]).unwrap_or_default());
    let whole = |v: Option<String>| amount(&v?);
    let (Some(prescaler), Some(period)) = (whole(prescaler), whole(period)) else { return Some(Err("its prescaler or period is not a plain number in the file".into())) };
    if ioc.get(&format!("{ip}.Dithering")).is_some_and(|d| !is_off(d) && !d.to_uppercase().contains("DISABLE")) {
        return Some(Err("it uses dithering".into()));
    }
    let center = mode.to_uppercase().contains("CENTER"); // counts up and down again
    let tick = clock / (prescaler + 1.0);
    let steps = if center { 2.0 * period } else { period + 1.0 };
    let mut parts = vec![];
    for c in &channels {
        let n = c.split(' ').next().unwrap_or("");
        // turned round by its mode or polarity: then the pulse is the low part
        let turned = ioc.0.iter().filter_map(|(k, v)| Some((own(k)?, v))).any(|(k, v)| (k.starts_with("OCMode") || k.starts_with("OCPolarity")) && (k.contains(&format!("Generation{c}")) || k.ends_with(&format!("_{n}"))) && !v.ends_with("PWM1") && !v.ends_with("HIGH"));
        let pulse = value(&[&format!("Pulse-PWM Generation{c}"), &format!("PulseNoDither_{n}"), &format!("Pulse_{n}")]).unwrap_or("0".into());
        let name = c.split_once(' ').map_or(c.as_str(), |(_, rest)| rest);
        parts.push(match amount(&pulse) {
            Some(p) if !turned => {
                let high = if center { 2.0 * p } else { p }.min(steps);
                format!("{name} high for {} us ({}%)", say(high / tick * 1e6, "").trim(), (high / steps * 1000.0).round() / 10.0)
            }
            _ => name.to_string(),
        });
    }
    Some(Ok(format!("PWM of {}: {}", say(tick / steps, "Hz"), parts.join(", "))))
}

/// The clock and the rates that this project really gives, calculated from the saved file.
pub fn rates(ioc: &Ioc, names: &Dictionary) -> Vec<String> {
    let mut out = vec![];
    let main: Vec<String> = [("SYSCLK", "RCC.SYSCLKFreq_VALUE"), ("HCLK", "RCC.HCLKFreq_Value")].iter().filter_map(|(n, k)| Some(format!("{n} {}", say(number(ioc, k)?, "Hz")))).collect();
    if !main.is_empty() {
        out.push(main.join(", "));
    }
    for ip in all_of(ioc, crate::re!(r"^SPI\d+$")) {
        match spi(ioc, ip) {
            Some((_, real, Some(noted))) if (real - noted).abs() > noted * 0.01 => out.push(format!("{ip}: unknown. By its clock it is {}, but CubeMX noted {}", say(real, "bit/s"), say(noted, "bit/s"))),
            Some((by, real, _)) => out.push(format!("{ip}: {} (prescaler {by})", say(real, "bit/s"))),
            None => {} // a slave gets its clock from outside
        }
    }
    for ip in all_of(ioc, crate::re!(r"^(?:LP)?US?ART\d+$")) {
        if !modes_on(ioc, ip).iter().any(|m| m.contains("ASYNC") && !m.contains("SYNC_") || m.contains("Asynchronous")) {
            continue;
        }
        let default = names.default_of(ioc, ip, "BaudRate");
        out.push(match uart(ioc, ip, default) {
            Some((_, asked, false)) => format!("{ip}: {asked} baud is not possible with its clock"),
            Some((real, asked, true)) => format!("{ip}: {asked} baud, really {real:.0} ({:+.2}%)", ((real / asked - 1.0) * 1e4).round() / 100.0 + 0.0),
            None => format!("{ip}: unknown, the file does not give its clock or baud rate"),
        });
    }
    for ip in all_of(ioc, crate::re!(r"^I2C\d+$")) {
        if let Some((real, asked)) = i2c(ioc, ip) {
            out.push(format!("{ip}: {}, really {}", say(asked, "Hz"), say(real, "Hz")));
        }
    }
    for ip in all_of(ioc, crate::re!(r"^(?:FD)?CAN\d*$")) {
        out.push(match can(ioc, ip) {
            Ok((bits, None)) => format!("{ip}: {}", bits.say()),
            Ok((bits, Some(data))) => format!("{ip}: {}, data phase {}", bits.say(), data.say()),
            Err(why) => format!("{ip}: unknown, because {why}"),
        });
    }
    for ip in all_of(ioc, crate::re!(r"^TIM\d+$")) {
        match pwm(ioc, ip, &|key| names.default_of(ioc, ip, key)) {
            Some(Ok(text)) => out.push(format!("{ip}: {text}")),
            Some(Err(why)) => out.push(format!("{ip}: unknown, because {why}")),
            None => {}
        }
    }
    out
}

/// What the saved file shows and the compiler does not: settings that hardly ever work on the board.
pub fn warnings(ioc: &Ioc, names: &Dictionary) -> Vec<String> {
    let mut out = vec![];
    for ip in all_of(ioc, crate::re!(r"^SPI\d+$")) {
        if let Some((2, real, _)) = spi(ioc, ip).filter(|(_, real, _)| *real > 50e6) {
            out.push(format!("{ip} runs at {}: prescaler 2 is the default of CubeMX, and few devices are that fast. {ip}: Prescaler (for Baud Rate)=16 makes it {}", say(real, "bit/s"), say(real / 8.0, "bit/s")));
        }
    }
    for ip in all_of(ioc, crate::re!(r"^(?:LP)?US?ART\d+$")) {
        let default = names.default_of(ioc, ip, "BaudRate");
        match uart(ioc, ip, default) {
            Some((_, asked, false)) => out.push(format!("{ip} cannot do {asked} baud with its clock: HAL_UART_Init stops with an error. Change its clock, or add {ip}: ClockPrescaler=... if it has that setting")),
            Some((real, asked, _)) if (real / asked - 1.0).abs() > 0.02 => out.push(format!("{ip} gives {real:.0} baud instead of {asked}, more than 2% off. The other side may read wrong characters: change its clock or baud rate")),
            _ => {}
        }
    }
    for ip in all_of(ioc, crate::re!(r"^(?:FD)?CAN\d*$")) {
        let Ok((bits, data)) = can(ioc, ip) else { continue };
        let sum = bits.sum(&format!("{ip}: {}Prescaler", if ip.starts_with("FD") { "Nominal " } else { "" }));
        let (rate, usual) = (bits.rate(), [1000.0, 800.0, 666.667, 500.0, 400.0, 250.0, 200.0, 125.0, 100.0, 95.238, 83.333, 62.5, 50.0, 47.619, 33.333, 20.0, 10.0, 5.0]);
        if rate > 1.005e6 {
            out.push(format!("{ip} runs at {}, but a CAN bus does 1 Mbit/s at most{}. {}", say(rate, "bit/s"), if data.is_some() { " outside the data phase" } else { "" }, sum));
        } else if !usual.iter().any(|u| (rate / (u * 1e3) - 1.0).abs() < 0.005) {
            out.push(format!("{ip} runs at {}, which is not a usual CAN rate such as 1000, 500, 250 or 125 kbit/s. All devices on a bus need the same rate. {sum}", say(rate, "bit/s")));
        }
        if let Some(data) = data {
            let why = if data.rate() > 8.04e6 {
                "but 8 Mbit/s is the most".into()
            } else if data.rate() < rate * 0.995 {
                format!("slower than the rest with {}", say(rate, "bit/s"))
            } else {
                continue;
            };
            out.push(format!("The data phase of {ip} runs at {}, {why}. {}", say(data.rate(), "bit/s"), data.sum(&format!("{ip}: Data Prescaler"))));
        }
    }
    let usb = all_of(ioc, crate::re!(r"^USB(?:_OTG_FS|_DRD_FS)?$"));
    let given = ["USBFreq_Value", "USBOFSFreq_Value", "48MHZClocksFreq_Value"].iter().find_map(|k| number(ioc, &format!("RCC.{k}")));
    if let (Some(ip), Some(f)) = (usb.first(), given)
        && (f - 48e6).abs() > 48e6 * 0.0025
    {
        out.push(format!("{ip} gets {} instead of 48 MHz, so no computer will see it. Change the clock line, or give USB the HSI48 clock", say(f, "Hz")));
    }
    let family = ioc.text("Mcu.Family");
    // a Cortex-M0 has no priorities that FreeRTOS could mask
    let small = ["F0", "G0", "L0", "C0", "U0", "WB0", "WL3"].iter().any(|f| family == format!("STM32{f}"));
    if ioc.0.iter().any(|(k, v)| k.starts_with("Mcu.IP") && v.starts_with("FREERTOS")) && !small {
        let limit = ioc.0.iter().find(|(k, _)| k.starts_with("FREERTOS") && k.ends_with("configLIBRARY_MAX_SYSCALL_INTERRUPT_PRIORITY")).and_then(|(_, v)| v.parse::<u32>().ok()).unwrap_or(5);
        let base = ioc.text("NVIC.TimeBase");
        let above: Vec<String> = ioc
            .0
            .iter()
            .filter_map(|(k, v)| {
                let name = crate::re!(r"^NVIC\d?\.(\w+)_IRQn$").captures(k)?[1].to_string();
                let core = ["BusFault", "DebugMonitor", "HardFault", "MemoryManagement", "NonMaskableInt", "PendSV", "SVCall", "SecureFault", "SysTick", "UsageFault"].contains(&name.as_str());
                let priority = v.strip_prefix("true:")?.split(':').next()?.parse::<u32>().ok()?;
                (!core && !base.starts_with(&name) && priority < limit).then(|| format!("{name} ({priority})"))
            })
            .collect();
        if !above.is_empty() {
            out.push(format!("FreeRTOS stops the program when an interrupt with a priority below {limit} calls one of its functions. Below {limit} are: {}. Give them {limit} or more (irq ...; priority={limit}), or never call FreeRTOS in them", above.join(", ")));
        }
    }
    let cache = ioc.0.iter().any(|(k, v)| k.starts_with("CORTEX_M7") && k.ends_with(".CPU_DCache") && v == "Enabled");
    if cache && ioc.0.iter().any(|(k, _)| k.starts_with("Dma.") || crate::re!(r"^[GLH]PDMA\d+\.REQUEST_|^VP_[GLH]PDMA\d+_VS_").is_match(k)) {
        out.push("The data cache is on and DMA is used: the program and the DMA can see different data in the same buffer. Put DMA buffers in memory that the MPU keeps out of the cache, or clean and invalidate the cache around each transfer".into());
    }
    out
}

#[cfg(test)]
mod st;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mx::Real,
        setup::Mx,
        text::parse_plan,
    };
    use std::path::Path;

    fn step(line: &str) -> Step {
        single(&parse_plan(line).unwrap(), &Dictionary { ips: vec![], read: &|_| None }).remove(0)
    }

    const XML: &str = r#"<IP>
      <RefParameter Name="BaudRatePrescaler" Comment="Prescaler (for Baud Rate)" DefaultValue="P_2" Type="list">
        <Condition Expression="A&amp;B"/><PossibleValue Comment="2" Value="P_2"/><PossibleValue Comment="16" Value="P_16"/></RefParameter>
      <RefParameter Name="BaudRatePrescaler" Comment="Prescaler (for Baud Rate)" DefaultValue="P_2" Type="list"><PossibleValue Comment="2" Value="P_2"/></RefParameter>
      <RefParameter Name="Size" Comment="Data Size" DefaultValue="S_4" Type="list"><Condition Expression="X"/><PossibleValue Comment="4 Bits" Value="S_4"/></RefParameter>
      <RefParameter Name="Size" Comment="Data Size" DefaultValue="S_8" Type="list"><Condition Expression="Y"/><PossibleValue Comment="8 Bits" Value="S_8"/><PossibleValue Comment="16 Bits" Value="S_16"/></RefParameter>
      <RefParameter Name="Pulse" Comment="Pulse (16 bits value)" DefaultValue="0" Type="integer"/>
      <RefParameter Name="Rate" Comment="Rate" DefaultValue="=Clock/2" Type="integer"/>
      <RefParameter Name="Channel" Comment="Channel" DefaultValue="C_1" Type="list"><PossibleValue Comment="Channel 1" Value="C_1"/><PossibleValue Comment="Channel 12" Value="C_12"/></RefParameter>
      <RefMode Name="PWM1 CH1" Group="PWM Channel 1"><Parameter Name="Pulse"/></RefMode>
      <RefMode Name="PWM2 CH2" Group="PWM Channel 2"><Parameter Name="Pulse"/></RefMode>
      <ModeLogicOperator Name="OR"><!-- <Mode Name="Old"/> -->
        <Mode Name="Mode"><Mode Name="Master" UserName="Full-Duplex Master"><Signal Name="X"/></Mode><Mode Name="Slave" UserName="Full-Duplex Slave"/></Mode>
        <Mode Name="State" UserName="Activated"><Mode Name="X_Activate" UserName="Activated"/></Mode>
        <Mode Name="IN1"/>
        <Mode Name="Clock Source   "><Mode Name = "Internal" UserName="Internal Clock"/></Mode>
      </ModeLogicOperator></IP>"#;

    #[test]
    fn a_setting_is_found_in_the_file_by_the_names_of_st() {
        let read = |_: &str| Some(Rc::new(Names::parse(XML)));
        let names = Dictionary { ips: vec![("X1".into(), "x".into()), ("X2".into(), "x".into())], read: &read };
        let ioc = Ioc::parse("Mcu.IP0=X1\nPA5.Signal=X1_SCK\nPA5.Mode=Master\nPA6.Signal=X10_SCK\nPA6.Mode=Slave\nX1.BaudRatePrescaler=P_16\nX1.Pulse-PWM1\\ CH1=100\nX1.Pulse-PWM2\\ CH2=200\nX1.Rank-4\\#Regular=1\nX1.Channel-4\\#Regular=C_1\nX1.Rank-1\\#Regular=2\nX1.Channel-1\\#Regular=C_12\nX1.InjectedRank-0\\#Injected=1\nX1.Channel-0\\#Injected=C_12\nSH.S_X1_CH1.0=X1_CH1,IN1\n");
        let say = |line: &str| match names.verdict(&ioc, &step(line), &[]) {
            Verdict::Saved => "saved".to_string(),
            Verdict::Open => "open".into(),
            Verdict::Differs(why) => why,
        };
        for good in ["X1: Mode=Full-Duplex Master", "x1: Prescaler=16", "X1: IN1=on", "X1: PWM Channel 2 > Pulse=200", "X1: Rank 2 > Channel=Channel 12", "X1: Injected Rank 1 > Channel=Channel 12", "X1: X_Injected_ConversionMode > Rank 1 > Channel=Channel 12", "X1: Activated=off"] {
            assert_eq!(say(good), "saved", "{good}");
        }
        // two defaults and no line in the file, a default that is calculated, two channels, a word on no list, no such name
        for open in ["X1: Data Size=8 Bits", "X1: Rate=5", "X1: Pulse=100", "X1: Prescaler=7", "X1: Colour=red", "X9: Mode=Slave", "X1: Clock Source=Internal Clock", "X1: Elsewhere > Pulse=1", "X1: Rank 5 > Channel=Channel 1"] {
            assert_eq!(say(open), "open", "{open}");
        }
        for (bad, why) in [
            ("X1: Mode=Full-Duplex Slave", "X1: Mode is ['Full-Duplex Master'] in the saved file"),
            ("X1: Mode=off", "X1: Mode is ['Full-Duplex Master'] in the saved file"),
            ("X1: Prescaler=2", "X1: Prescaler is 16 in the saved file"),
            ("X1: PWM Channel 1 > Pulse=200", "X1: PWM Channel 1 > Pulse is 100 in the saved file"),
            ("X1: Rank 1 > Channel=Channel 12", "X1: Rank 1 > Channel is Channel 1 in the saved file"),
            ("X1: Data Size=16 Bits", "X1: Data Size is 4 Bits, ST's default, in the saved file"),
            ("X2: Mode=Full-Duplex Slave", "X2 is not in the saved file"),
        ] {
            assert_eq!(say(bad), why, "{bad}");
        }
    }

    #[test]
    fn the_side_of_a_peripheral_is_compared() {
        let read = |_: &str| Some(Rc::new(Names::default()));
        let names = Dictionary { ips: vec![("I2C2".into(), "x".into())], read: &read };
        let ioc = Ioc::parse("CortexM33S.IPs=RCC\\:I,I2C2\\:I\nCortexM33NS.IPs=RCC,USART3\\:I\n");
        assert_eq!(names.verdict(&ioc, &step("I2C2: context=secure"), &[]), Verdict::Saved);
        assert!(matches!(names.verdict(&ioc, &step("I2C2: context=non-secure"), &[]), Verdict::Differs(w) if w.contains("is M33S")));
    }

    #[test]
    fn pins_dma_tasks_and_the_clock_are_compared_with_all_their_options() {
        let gpio = r#"<RefParameter Name="PinState" Comment="GPIO output level" DefaultValue="GPIO_PIN_RESET"><PossibleValue Value="GPIO_PIN_RESET" Comment="Low"/><PossibleValue Value="GPIO_PIN_SET" Comment="High"/></RefParameter>
          <RefParameter Name="GPIO_PuPdOD" Comment="GPIO Pull-up/Pull-down" DefaultValue="GPIO_PULLUP"><PossibleValue Value="GPIO_PULLUP" Comment="Pull-up"/></RefParameter>
          <RefParameter Name="GPIO_PuPd" Comment="GPIO Pull-up/Pull-down" DefaultValue="GPIO_NOPULL"><PossibleValue Value="GPIO_NOPULL" Comment="No pull-up and no pull-down"/><PossibleValue Value="GPIO_PULLUP" Comment="Pull-up"/></RefParameter>
          <RefParameter Name="GPIO_ModeDefaultEXTI" Comment="GPIO mode" DefaultValue="GPIO_MODE_IT_RISING"><PossibleValue Value="GPIO_MODE_IT_RISING" Comment="External Interrupt Mode with Rising edge trigger detection"/><PossibleValue Value="GPIO_MODE_IT_FALLING" Comment="External Interrupt Mode with Falling edge trigger detection"/></RefParameter>
          <RefParameter Name="Mode" Comment="Mode" DefaultValue="DMA_NORMAL"><PossibleValue Value="DMA_NORMAL" Comment="Normal"/><PossibleValue Value="DMA_CIRCULAR" Comment="Circular"/></RefParameter>
          <RefParameter Name="PeriphDataAlignment" Comment="Peripheral Data Alignment" DefaultValue="DMA_PDATAALIGN_BYTE"><PossibleValue Value="DMA_PDATAALIGN_BYTE" Comment="Byte"/><PossibleValue Value="DMA_PDATAALIGN_HALFWORD" Comment="Half Word"/></RefParameter>
          <RefParameter Name="MemDataAlignment" Comment="Memomry Data Alignment" DefaultValue="DMA_MDATAALIGN_BYTE"><PossibleValue Value="DMA_MDATAALIGN_BYTE" Comment="Byte"/><PossibleValue Value="DMA_MDATAALIGN_HALFWORD" Comment="Half Word"/></RefParameter>"#;
        let names = Dictionary { ips: vec![("GPIO".into(), "x".into()), ("DMA".into(), "x".into())], read: &|_| Some(Rc::new(Names::parse(gpio))) };
        let ioc = Ioc::parse("PC13.Signal=GPXTI13\nPC13.GPIO_ModeDefaultEXTI=GPIO_MODE_IT_FALLING\nPB0.Signal=GPIO_Output\nPB0.PinState=GPIO_PIN_SET\nPB0.PinAttribute=CortexM33NS\nDma.USART2_RX.0.Mode=DMA_CIRCULAR\nDma.USART2_RX.0.PeriphDataAlignment=DMA_PDATAALIGN_HALFWORD\nDma.USART2_RX.0.MemDataAlignment=DMA_MDATAALIGN_HALFWORD\nRCC.HSE_VALUE=8000000\nRCC.HCLKFreq_Value=168000000\nRCC.SYSCLKSource=RCC_SYSCLKSOURCE_PLLCLK\nFREERTOS.Tasks01=blink,40,128,StartBlink,Default,NULL,Dynamic,NULL,NULL;log,24,256,StartLog,Default\nFREERTOS.Queues01=q,16,uint32_t,0\n");
        let of = |line: &str| -> String {
            let all = compare(&ioc, &parse_plan(line).unwrap(), &[], &names);
            all.iter().map(|(s, v)| format!("{}: {}", s.line, match v { Verdict::Saved => "saved", Verdict::Open => "open", Verdict::Differs(why) => why })).collect::<Vec<_>>().join(" | ")
        };
        assert_eq!(of("pin PC13=GPIO_EXTI13; edge=falling; pull=up"), "pin PC13=GPIO_EXTI13: saved | pin PC13; edge=falling: saved | pin PC13; pull=up: PC13: pull is No pull-up and no pull-down, ST's default, in the saved file");
        assert_eq!(of("pin PB0=GPIO_Output; level=High; context=non-secure"), "pin PB0=GPIO_Output: saved | pin PB0; level=High: saved | pin PB0; context=non-secure: saved");
        assert!(of("pin PB0; context=secure").ends_with("PB0: context is CortexM33NS in the saved file"));
        for good in ["dma USART2_RX; Mode=Circular; Data Width=Half Word", "task blink; priority=High; stack=128; entry=StartBlink", "queue q; size=16; item=uint32_t", "clock hse=8; source=PLL; hclk=168"] {
            assert_eq!(of(good), format!("{good}: saved"));
        }
        for (bad, why) in [
            ("dma USART2_RX; Mode=Normal", "dma USART2_RX: Mode is Circular in the saved file"),
            ("dma USART2_RX; Data Width=Byte", "dma USART2_RX: Peripheral Data Width is Half Word in the saved file"),
            ("task log; priority=High", "task log: priority is normal in the saved file"),
            ("task blink; stack=512", "task blink: stack is 128 in the saved file"),
            ("clock hse=25; hclk=168", "hse is 8000000 in the saved file"),
            ("clock source=HSI", "source is PLLCLK in the saved file"),
        ] {
            assert_eq!(of(bad), format!("{bad}: {why}"));
        }
        // F4 does not say which clock the PLL gets
        assert_eq!(of("clock pll=HSE; hclk=168"), "clock pll=HSE; hclk=168: open");
    }

    #[test]
    fn a_number_is_the_same_however_it_was_typed() {
        assert_eq!(["16", "0x10", "17-1", "15 + 1"].map(amount), [Some(16.0); 4]);
        assert_eq!(["", "-", "MY_CONST", "MY-1"].map(amount), [None; 4]);
    }

    #[test]
    fn the_last_word_about_a_setting_counts() {
        let steps = parse_plan("TIM3: Prescaler=1; Pulse=5\npin PA5=GPIO_Output\ntim3: prescaler=2").unwrap();
        let single = |steps: &[Step]| single(steps, &Dictionary { ips: vec![], read: &|_| None });
        assert_eq!(single(&steps).iter().map(|s| s.line.as_str()).collect::<Vec<_>>(), ["pin PA5=GPIO_Output", "TIM3: Pulse=5", "tim3: prescaler=2"]);
    }

    /// Eight data pins without the mode of their port: CubeMX and the compiler are content, and the memory never answers.
    #[test]
    fn pins_that_no_mode_uses_are_named() {
        let ioc = Ioc::parse("PF0.Signal=OCTOSPIM_P2_IO0\nPF1.Signal=OCTOSPIM_P2_IO1\nPF2.Signal=OCTOSPIM_P2_IO2\nPA2.Signal=USART2_TX\nPA2.Mode=Asynchronous\nPA0.Signal=S_TIM2_CH1\nSH.S_TIM2_CH1.0=TIM2_CH1,PWM Generation1 CH1\nPC1.Signal=GPIO_Output\nPC13.Signal=GPXTI13\nPB3.Signal=I2C2_SDA");
        let plan = |t: &str| loose_pins(&ioc, &parse_plan(t).unwrap());
        let found = plan("pin PF0=OCTOSPIM_P2_IO0\npin pf1=OCTOSPIM_P2_IO1\npin PA2=USART2_TX\npin PA0=TIM2_CH1\npin PC1=output\npin PC13=GPIO_EXTI13\npin PB3=I2C2_SDA; pull=up");
        assert!(found.len() == 2 && found[0].starts_with("PB3 has a signal of I2C2") && found[1].starts_with("PF0, PF1 have a signal of OCTOSPIM"), "{found:?}");
        assert!(plan("pin PA2=USART2_TX\nOCTOSPI2: Mode=Octo SPI").is_empty()); // pins that the plan does not name may be meant so
        assert!(is_of("OCTOSPIM_P2_IO0", "OCTOSPI2") && !is_of("OCTOSPIM_P2_IO0", "SPI2") && is_of("OCTOSPI1_IO3", "OCTOSPI1") && !is_of("USART10_TX", "USART1"));
    }

    /// Two lists have the same name, one in each group; each line is about its own.
    #[test]
    fn lists_with_one_name_are_told_apart_by_their_values() {
        let group = |n: u32| format!(r#"<Mode Name="Group{n}" UserName="Group {n}"><Mode Name="S{n}" UserName="Sampling"><Mode Name="s{n}_1" UserName="G{n}_IO1"><Signal Name="G{n}_IO1"/></Mode><Mode Name="s{n}_2" UserName="G{n}_IO2"><Signal Name="G{n}_IO2"/></Mode></Mode></Mode>"#);
        let xml = [group(1), group(4)].concat();
        let read = |_: &str| Some(Rc::new(Names::parse(&xml)));
        let names = Dictionary { ips: vec![("TSC".into(), "x".into())], read: &read };
        let steps = parse_plan("TSC: Sampling=G1_IO1; Sampling=G4_IO2").unwrap();
        assert_eq!(single(&steps, &names).len(), 2);
        let good = "Mcu.IP0=TSC\nPB12.Mode=s1_1\nPB12.Signal=TSC_G1_IO1\nPC7.Mode=s4_2\nPC7.Signal=TSC_G4_IO2";
        let of = |file: &str, steps: &[Step]| compare(&Ioc::parse(file), steps, &[], &names).into_iter().map(|(_, v)| v).collect::<Vec<_>>();
        assert_eq!(of(good, &steps), [Verdict::Saved, Verdict::Saved]);
        // either one that is missing is seen, and so is another choice in the same group
        assert!(matches!(&of(&good.replace("s1_1", "x"), &steps)[..], [Verdict::Differs(_), Verdict::Saved]) && matches!(&of(&good.replace("s4_2", "x"), &steps)[..], [Verdict::Saved, Verdict::Differs(_)]));
        assert!(matches!(&of(&good.replace("s4_2", "s4_1"), &steps)[..], [Verdict::Saved, Verdict::Differs(why)] if why.contains("G4_IO1")));
        let path = parse_plan("TSC: Group 4 > Sampling=G4_IO2; Group 1 > Sampling=off").unwrap();
        assert!(matches!(&of(good, &path)[..], [Verdict::Saved, Verdict::Differs(why)] if why.contains("G1_IO1")));
        // of two for the same list the last one still counts
        assert_eq!(single(&parse_plan("TSC: Sampling=G1_IO1\nTSC: Sampling=G1_IO2").unwrap(), &names).len(), 1);
    }

    /// An input of a timer that takes the pin of its neighbour can only be 'Indirect', and CubeMX does not write that down.
    #[test]
    fn what_a_mode_allows_comes_before_the_default() {
        let xml = r#"<RefParameter Name="Sel" Comment="IC Selection" DefaultValue="DIRECT"><PossibleValue Value="DIRECT" Comment="Direct"/><PossibleValue Value="INDIRECT" Comment="Indirect"/></RefParameter>
            <RefMode Name="own" Group="Input Capture Channel 1"><Parameter Name="Sel"/></RefMode>
            <RefMode Name="next" Group="Input Capture Channel 1"><Parameter Name="Sel"><PossibleValue>INDIRECT</PossibleValue></Parameter></RefMode>"#;
        let read = |_: &str| Some(Rc::new(Names::parse(xml)));
        let names = Dictionary { ips: vec![("TIM2".into(), "x".into())], read: &read };
        let of = |mode: &str, line: &str| compare(&Ioc::parse(&format!("Mcu.IP0=TIM2\nTIM2.Channel-{mode}=C_1")), &parse_plan(line).unwrap(), &[], &names).remove(0).1;
        let line = |v: &str| format!("TIM2: Input Capture Channel 1 > IC Selection={v}");
        assert_eq!([of("next", &line("Indirect")), of("own", &line("Direct"))], [Verdict::Saved, Verdict::Saved]);
        assert!(matches!(of("next", &line("Direct")), Verdict::Differs(why) if why.contains("Indirect")) && matches!(of("own", &line("Indirect")), Verdict::Differs(_)));
    }

    #[test]
    fn a_bus_clock_must_fit_the_one_before_it() {
        let u5 = "Mcu.Family=STM32U5\nRCC.SYSCLKFreq_VALUE=160000000\nRCC.HCLKFreq_Value=160000000\nRCC.AHBFreq_Value=160000000\nRCC.APB1Freq_Value=80000000\nRCC.APB1CLKDivider=RCC_HCLK_DIV2\n";
        let h7 = "Mcu.Family=STM32H7\nRCC.SYSCLKFreq_VALUE=400000000\nRCC.HPRE=RCC_HCLK_DIV2\nRCC.HCLKFreq_Value=200000000\nRCC.APB1Freq_Value=100000000\nRCC.D2PPRE1=RCC_APB1_DIV2\n";
        assert_eq!([old_clock(&Ioc::parse(u5)), old_clock(&Ioc::parse(h7)), old_clock(&Ioc::parse("Mcu.Family=STM32F4\n"))], [None, None, None]);
        assert_eq!(old_clock(&Ioc::parse(&u5.replace("AHBFreq_Value=16", "AHBFreq_Value=8"))).unwrap(), "AHB is 80 MHz in the saved file, but with HCLK at 160 MHz it has to be 160 MHz");
        assert!(old_clock(&Ioc::parse(&h7.replace("RCC.HPRE=RCC_HCLK_DIV2\n", ""))).unwrap().starts_with("HCLK is 200 MHz"));
        assert!(old_clock(&Ioc::parse(&u5.replace("CLKDivider=RCC_HCLK_DIV2", "CLKDivider=RCC_HCLK_DIV1"))).unwrap().contains("APB1"));
    }

    #[test]
    fn a_default_counts_only_for_what_is_there() {
        let xml = r#"<IP><RefParameter Name="Sep-1" Comment="  ____ Parameters for Channel 1 ____" Type="subtitle"/><RefParameter Name="Sep-2" Comment="  ____ Parameters for Channel 2 ____" Type="subtitle"/>
            <RefParameter Name="IC1Filter" Comment="Input Filter" DefaultValue="0" Type="integer"/><RefParameter Name="IC2Filter" Comment="Input Filter" DefaultValue="0" Type="integer"/>
            <RefParameter Name="Pulse" Comment="Pulse" DefaultValue="0" Type="integer"/><RefParameter Name="SamplingTime" Comment="Sampling Time" DefaultValue="3" Type="integer"/>
            <RefParameter Name="Odd" Comment="Odd" DefaultValue="1" Type="integer"><Condition Expression="STM32X9"/></RefParameter>
            <RefMode Name="PWM Generation1 CH1" Group="PWM Generation Channel 1"><Parameter Name="Pulse"/></RefMode><RefMode Name="PWM Generation3 CH3" Group="PWM Generation Channel 3"><Parameter Name="Pulse"/></RefMode>
            <RefMode Name="Encoder" Group="Encoder"><Parameter Name="Sep-1"/><Parameter Name="IC1Filter"/><Parameter Name="Sep-2"/><Parameter Name="IC2Filter"/></RefMode></IP>"#;
        let read = |_: &str| Some(Rc::new(Names::parse(xml)));
        let names = Dictionary { ips: vec![("TIM1".into(), "x".into())], read: &read };
        let ioc = Ioc::parse("Mcu.UserName=STM32F446RETx\nMcu.IP0=TIM1\nTIM1.Channel-PWM\\ Generation1\\ CH1=1\nTIM1.Rank-0\\#Regular=1\nTIM1.VirtualMode=Encoder\nTIM1.IC1Filter=6\nTIM1.IC2Filter=7\nTIM1.Odd-Dummy=1\nPA0.Signal=GPIO_Input\n");
        let of = |line: &str| names.verdict(&ioc, &step(line), &[]);
        for good in ["TIM1: PWM Generation Channel 1 > Pulse=0", "TIM1: Rank 1 > Sampling Time=3", "TIM1: Parameters for Channel 1 > Input Filter=6", "TIM1: Parameters for Channel 2 > Input Filter=7"] {
            assert_eq!(of(good), Verdict::Saved, "{good}");
        }
        for open in ["TIM1: PWM Generation Channel 3 > Pulse=0", "TIM1: Rank 2 > Sampling Time=3", "TIM1: Rank 1 > Odd=999"] {
            assert_eq!(of(open), Verdict::Open, "{open}");
        }
        assert!(matches!(of("TIM1: Parameters for Channel 1 > Input Filter=5"), Verdict::Differs(_)));
        assert_eq!(compare(&ioc, &parse_plan("pin PA0=GPIO_Input; mode=Input mode").unwrap(), &[], &names)[1].1, Verdict::Saved);
    }

    #[test]
    fn what_stands_in_the_file_counts_and_not_what_could_stand_there() {
        let read = |_: &str| {
            Some(Rc::new(Names::parse(
                r#"<RefParameter Name="PulsePlain_1" Comment="Pulse (16 bits value)" DefaultValue="0" Type="integer"/><RefParameter Name="PulseDither_1" Comment="Pulse (28 bits value)" DefaultValue="0" Type="integer"/>
                <RefMode Name="PWM1 CH1" Group="PWM Channel 1"><Parameter Name="PulsePlain_1"/><Parameter Name="PulseDither_1"/></RefMode>
                <RefParameter Name="WIDTH_GPDMACH0" Comment="Data Width" DefaultValue="Byte" TabName="CH0" Type="string"/><RefParameter Name="WIDTH_GPDMACH5" Comment="Data Width" DefaultValue="Byte" TabName="CH5" Type="string"/>"#,
            )))
        };
        let names = Dictionary { ips: vec![("TIM3".into(), "x".into()), ("GPDMA1".into(), "x".into())], read: &read };
        let ioc = Ioc::parse("Mcu.IP0=TIM3\nMcu.IP1=GPDMA1\nPA6.Signal=TIM3_CH1\nPA6.Mode=PWM1 CH1\nTIM3.PulsePlain_1=1000\nGPDMA1.REQUEST_GPDMACH0=GPDMA1_REQUEST_SPI1_TX\n");
        let say = |line: &str| compare(&ioc, &parse_plan(line).unwrap(), &[], &names).remove(0).1;
        assert!(matches!(say("TIM3: PWM Channel 1 > Pulse=0"), Verdict::Differs(w) if w.contains("is 1000")));
        // channel 5 is not in use, so its default says nothing
        assert_eq!([say("GPDMA1: CH0 > Data Width=Byte"), say("GPDMA1: CH5 > Data Width=Byte")], [Verdict::Saved, Verdict::Open]);
        // a dma line stands for its interrupt too
        assert!(matches!(say("dma SPI1_TX"), Verdict::Differs(w) if w.contains("interrupt")));
        let with = Ioc(ioc.0.iter().cloned().chain([("NVIC.GPDMA1_Channel0_IRQn".to_string(), "true:0:0".to_string())]).collect());
        assert!(!matches!(compare(&with, &parse_plan("dma SPI1_TX").unwrap(), &[], &names)[0].1, Verdict::Differs(_)));
        assert!(!matches!(say("irq GPDMA1 Channel 0 global interrupt=off\ndma SPI1_TX"), Verdict::Differs(w) if w.contains("interrupt")));
    }

    #[test]
    fn the_chip_the_security_and_the_toolchain_are_compared_too() {
        let ioc = Ioc::parse("Mcu.CPN=STM32U575ZIT6Q\nMcu.UserName=STM32U575ZITxQ\nMcu.ContextProject=TrustZoneDisabled\nProjectManager.TargetToolchain=STM32CubeIDE\n");
        let of = |plan: &str| compare(&ioc, &parse_plan(plan).unwrap(), &[], &Dictionary { ips: vec![], read: &|_| None }).remove(0).1;
        assert!([of("new STM32U575ZIT6Q; trustzone=off"), of("toolchain CubeIDE"), of("toolchain STM32CubeIDE")].iter().all(|v| *v == Verdict::Saved));
        for wrong in ["new STM32U575ZIT6Q; trustzone=on", "new STM32F446RET6", "toolchain CMake"] {
            assert!(matches!(of(wrong), Verdict::Differs(_)), "{wrong}");
        }
        assert_eq!(of("new STM32U575ZIT6Q; mpu=no"), Verdict::Open);
    }

    fn numbers(text: &str) -> Vec<String> {
        rates(&Ioc::parse(text), &Dictionary { ips: vec![], read: &|_| None })
    }

    #[test]
    fn the_rates_are_those_of_the_chip() {
        // up and down is half as fast as up only, which a first version of this got wrong
        let motor = "Mcu.IP0=TIM1\nRCC.APB2Freq_Value=84000000\nRCC.APB2CLKDivider=RCC_HCLK_DIV2\nRCC.APB2TimFreq_Value=168000000\nTIM1.Prescaler=0\nTIM1.Period=4200\nTIM1.Pulse-PWM\\ Generation1\\ CH1\\ CH1N=1050\nTIM1.Channel-PWM\\ Generation1\\ CH1\\ CH1N=TIM_CHANNEL_1\n";
        assert_eq!(numbers(&format!("{motor}TIM1.CounterMode=TIM_COUNTERMODE_CENTERALIGNED1")), ["TIM1: PWM of 20 kHz: CH1 CH1N high for 12.5 us (25%)"]);
        assert_eq!(numbers(motor), ["TIM1: PWM of 39.99 kHz: CH1 CH1N high for 6.25 us (25%)"]);
        // CubeMX 6.18 saved the clock from before the bus was divided
        assert_eq!(numbers(&motor.replace("=168000000", "=84000000")), numbers(motor));
        assert!(numbers(&motor.replace("=168000000", "=84000000").replace("Mcu.IP0", "Mcu.Family=STM32H7\nMcu.IP0"))[0].contains("unknown"));
        assert!(numbers(&format!("{motor}VP_TIM1_VS_ClockSourceINT.Signal=TIM1_VS_ClockSourceINT\nVP_TIM1_VS_ClockSourceINT.Mode=ClockSourceETR_Mode2"))[0].contains("unknown"));
        assert!(numbers(&motor.replace("TIM1.Period=4200\n", ""))[0].contains("unknown")); // no default is known here
        assert_eq!(numbers(&format!("{motor}TIM1.OCPolarity_1=TIM_OCPOLARITY_LOW")), ["TIM1: PWM of 39.99 kHz: CH1 CH1N"]);
        let ports = "Mcu.IP0=SPI1\nMcu.IP1=USART3\nMcu.IP2=LPUART1\nMcu.IP3=SPI2\nRCC.SPI123Freq_Value=160000000\nRCC.USART234578Freq_Value=160000000\nRCC.LPUART1Freq_Value=48000000\nSPI1.Mode=SPI_MODE_MASTER\nSPI1.BaudRatePrescaler=SPI_BAUDRATEPRESCALER_16\nSPI2.Mode=SPI_MODE_SLAVE\nUSART3.BaudRate=420000\nUSART3.VirtualMode=VM_ASYNC\nLPUART1.BaudRate=9600\nPA2.Signal=LPUART1_TX\nPA2.Mode=Asynchronous\n";
        assert_eq!(numbers(ports), ["SPI1: 10 Mbit/s (prescaler 16)", "LPUART1: 9600 baud is not possible with its clock", "USART3: 420000 baud, really 419948 (-0.01%)"]);
        let bus = "Mcu.Family=STM32F4\nMcu.IP0=I2C1\nRCC.APB1Freq_Value=45000000\n";
        assert_eq!([numbers(bus), numbers(&format!("{bus}I2C1.I2C_Mode=I2C_Fast"))].concat(), ["I2C1: 100 kHz, really 100 kHz", "I2C1: 400 kHz, really 394.737 kHz"]);
        // by eight, an F4 can only give 45 MHz / 22 or / 23, and the U5 drops the last bit
        let fast = "Mcu.Family=STM32F4\nMcu.IP0=USART3\nRCC.APB1Freq_Value=45000000\nUSART3.VirtualMode=VM_ASYNC\nUSART3.BaudRate=2000000\nUSART3.OverSampling=UART_OVERSAMPLING_8\n";
        assert_eq!(numbers(fast), ["USART3: 2000000 baud, really 2045455 (+2.27%)"]);
        assert_eq!(numbers(&fast.replace("STM32F4", "STM32U5").replace("=2000000", "=1900000")), ["USART3: 1900000 baud, really 1956522 (+2.97%)"]);
        assert_eq!(numbers(&fast.replace("=2000000", "=9600").replace("_8", "_16")), ["USART3: 9600 baud, really 9601 (+0.01%)"]);
        assert!(numbers(&format!("{ports}SPI1.CalculateBaudRate=5.0 MBits/s"))[0].starts_with("SPI1: unknown. By its clock it is 10 Mbit/s, but CubeMX noted 5 Mbit/s"));
        assert_eq!(numbers(&format!("{ports}LPUART1.ClockPrescaler=PRESCALER_DIV2"))[1], "LPUART1: 9600 baud, really 9600 (+0.00%)");
        assert_eq!(numbers("Mcu.IP0=USART2\nUSART2.VirtualMode=VM_ASYNC"), ["USART2: unknown, the file does not give its clock or baud rate"]);
    }

    /// Settings, clocks and rates as CubeMX 6.18 saved them in projects of ours.
    #[test]
    fn the_rate_of_a_can_is_that_of_its_bit_timing() {
        let of = |text: &str| (numbers(text).concat(), warnings(&Ioc::parse(text), &Dictionary { ips: vec![], read: &|_| None }).concat());
        let old = "Mcu.Family=STM32F4\nMcu.IP0=CAN1\nRCC.APB1Freq_Value=42000000\nCAN1.BS1=CAN_BS1_11TQ\nCAN1.BS2=CAN_BS2_2TQ\nCAN1.Prescaler=6\n";
        assert_eq!(of(old), ("CAN1: 500 kbit/s (sample point 85.7%)".into(), String::new()));
        // CubeMX kept the numbers of the clock from before
        assert_eq!(of(&format!("{old}CAN1.CalculateBaudRate=571428\nCAN1.CalculateTimeBit=1750\nCAN1.CalculateTimeQuantum=125.0")), of(old));
        assert_eq!(of(&old.replace("CAN1", "CAN")).0, "CAN: 500 kbit/s (sample point 85.7%)");
        let new = "Mcu.Family=STM32U5\nMcu.IP0=FDCAN1\nRCC.APB1Freq_Value=160000000\nRCC.FDCANFreq_Value=80000000\n";
        let timed = format!("{new}FDCAN1.NominalPrescaler=5\nFDCAN1.NominalTimeSeg1=13\nFDCAN1.NominalTimeSeg2=2\n");
        assert_eq!(of(&timed), ("FDCAN1: 1 Mbit/s (sample point 87.5%)".into(), String::new()));
        // the mistake in our demo: it compiled without a warning
        let fast = of(&timed.replace("Prescaler=5", "Prescaler=1"));
        assert_eq!(fast.0, "FDCAN1: 5 Mbit/s (sample point 87.5%)");
        assert!(fast.1.starts_with("FDCAN1 runs at 5 Mbit/s, but a CAN bus does 1 Mbit/s at most. ") && fast.1.ends_with("here 80 MHz / (1 * 16): set FDCAN1: Nominal Prescaler=... or the time segments"), "{}", fast.1);
        assert!(of(new).1.starts_with("FDCAN1 runs at 1.667 Mbit/s")); // nothing set: the default of CubeMX
        assert!(of("Mcu.IP0=CAN\nRCC.APB1Freq_Value=42000000").1.starts_with("CAN runs at 875 kbit/s, which is not a usual CAN rate"));
        assert_eq!(of(&format!("{timed}FDCAN1.ClockDivider=FDCAN_CLOCK_DIV2")).0, "FDCAN1: 500 kbit/s (sample point 87.5%)");
        // the data phase counts only when it has a rate of its own
        let both = format!("{timed}FDCAN1.FrameFormat=FDCAN_FRAME_FD_BRS\n");
        assert!(of(&both).1.starts_with("The data phase of FDCAN1 runs at 26.667 Mbit/s, but 8 Mbit/s is the most. "));
        assert!(of(&format!("{both}FDCAN1.DataPrescaler=100")).1.starts_with("The data phase of FDCAN1 runs at 266.667 kbit/s, slower than the rest with 1 Mbit/s. "));
        assert_eq!(of(&both.replace("FD_BRS", "FD_NO_BRS")), of(&timed));
        let data = "FDCAN1.DataPrescaler=2\nFDCAN1.DataTimeSeg1=15\nFDCAN1.DataTimeSeg2=4\n";
        assert_eq!(of(&format!("{both}{data}")), ("FDCAN1: 1 Mbit/s (sample point 87.5%), data phase 2 Mbit/s (sample point 80%)".into(), String::new()));
        assert_eq!(of(&format!("{timed}FDCAN1.CalculateTimeBitNominal=0\nFDCAN1.CalculateTimeQuantumNominal=333.25")), of(&timed)); // 0 is no note
        for (more, why) in [("Mcu.IP1=FDCAN2\nFDCAN2.ClockDivider=FDCAN_CLOCK_DIV2", "different clock dividers"), ("FDCAN1.ClockCalibrationCCU=ENABLE", "calibration"), ("FDCAN1.NominalPrescaler=MY_PRESCALER_1", "plain numbers"), ("FDCAN1.ClockDivider=FDCAN_CLOCK_DIV0", "clock divider"), ("FDCAN1.CalculateTimeBitNominal=1666\nFDCAN1.CalculateTimeQuantumNominal=333.25", "older version")] {
            let (rate, doubt) = of(&format!("{timed}{more}"));
            assert!(rate.starts_with("FDCAN1: unknown") && rate.contains(why) && doubt.is_empty(), "{rate} {doubt}");
        }
        for file in ["Mcu.IP0=FDCAN1", "Mcu.IP0=FDCAN1\nRCC.FDCANFreq_Value=0"] {
            assert!(of(file).0.contains("unknown, because the file does not give its clock"));
        }
        // some chips have two time quanta in a segment by default; a bit of 1000 ns is left out as well
        let n6 = timed.replace("STM32U5", "STM32N6").replace("FDCAN1.NominalTimeSeg2=2\n", "FDCAN1.CalculateTimeQuantumNominal=62.5\n");
        assert_eq!(of(&n6), of(&timed));
        assert!(of(&n6.replace("STM32N6", "STM32U5")).0.contains("older version"));
        assert_eq!(of(&n6.replace("=62.5", "=0")), of(&timed));
        // there is one divider, and on a G4 only FDCAN1 sets it; there is one calibration unit
        let two = format!("{timed}Mcu.IP1=FDCAN2\nFDCAN2.NominalPrescaler=5\nFDCAN2.NominalTimeSeg1=13\nFDCAN2.NominalTimeSeg2=2\nFDCAN1.ClockDivider=FDCAN_CLOCK_DIV2\n");
        assert_eq!(numbers(&two.replace("STM32U5", "STM32G4")), ["FDCAN1: 500 kbit/s (sample point 87.5%)", "FDCAN2: 500 kbit/s (sample point 87.5%)"]);
        assert!(numbers(&two.replace("STM32U5", "STM32H7").replace("ClockDivider=FDCAN_CLOCK_DIV2", "ClockCalibrationCCU=ENABLE"))[1].contains("FDCAN2: unknown, because the clock calibration"));
    }

    #[test]
    fn what_the_compiler_does_not_see_is_named() {
        let of = |text: &str| warnings(&Ioc::parse(text), &Dictionary { ips: vec![], read: &|_| None });
        let bad = "Mcu.Family=STM32H7\nMcu.IP0=SPI1\nMcu.IP1=USART3\nMcu.IP2=USB_OTG_FS\nMcu.IP3=FREERTOS\nSPI1.Mode=SPI_MODE_MASTER\nRCC.APB2Freq_Value=160000000\nRCC.APB1Freq_Value=160000000\nUSART3.BaudRate=1200\nRCC.USBFreq_Value=40000000\nNVIC.TimeBase=TIM6_DAC_IRQn\nNVIC.TIM6_DAC_IRQn=true\\:0\\:0\nNVIC.SVCall_IRQn=true\\:0\\:0\nNVIC.USART3_IRQn=true\\:3\\:0\\:false\nNVIC.EXTI0_IRQn=true\\:5\\:0\\:false\nCORTEX_M7.CPU_DCache=Enabled\nDma.USART3_RX.0.Mode=DMA_CIRCULAR\n";
        let found = of(bad);
        let starts = ["SPI1 runs at 80 Mbit/s", "USART3 cannot do 1200 baud", "USB_OTG_FS gets 40 MHz", "FreeRTOS stops", "The data cache is on"];
        assert!(found.len() == starts.len() && found.iter().zip(starts).all(|(f, s)| f.starts_with(s)), "{found:#?}");
        assert!(found[3].contains("are: USART3 (3)."), "{}", found[3]);
        let good = bad.replace("RCC.USBFreq_Value=40", "RCC.USBFreq_Value=48").replace("=1200", "=115200").replace("true:3", "true:6").replace("true\\:3", "true\\:6").replace("Cache=Enabled", "Cache=Disabled") + "SPI1.BaudRatePrescaler=SPI_BAUDRATEPRESCALER_8\n";
        assert_eq!(of(&good), Vec::<String>::new());
        assert!(of("Mcu.IP0=USART1\nRCC.APB2Freq_Value=8000000\nUSART1.BaudRate=460800")[0].contains("more than 2% off"));
        // priorities are no matter on a Cortex-M0
        assert!(of("Mcu.Family=STM32G0\nMcu.IP0=FREERTOS\nNVIC.USART3_IRQn=true\\:3\\:0").is_empty());
    }

    #[test]
    fn hex_sw_gpdma_and_peripheral_clock_muxes_are_checked() {
        let xml = r#"<RefParameter Name="Init" Comment="Init Value" DefaultValue="0xFFFF" Type="hex"/>
            <RefParameter Name="DIRECTION_GPDMACH0" Comment="Direction" Group="Channel configuration" TabName="CH0" DefaultValue="DMA_MEMORY_TO_MEMORY" Type="list"><Condition Expression="SEM_REQ_SW_$IpInstanceCH0"/><PossibleValue Comment="Memory To Memory" Value="DMA_MEMORY_TO_MEMORY"/></RefParameter>
            <RefParameter Name="SRCINC_GPDMACH0" Comment="Source Address Increment After Transfer" Group="Source Data Setting" TabName="CH0" DefaultValue="DMA_SINC_FIXED" Type="list"><PossibleValue Comment="Disabled" Value="DMA_SINC_FIXED"/><PossibleValue Comment="Enabled" Value="DMA_SINC_INCREMENTED"/></RefParameter>
            <RefParameter Name="DESTINC_GPDMACH0" Comment="Destination Address Increment After Transfer" Group="Destination Data Setting" TabName="CH0" DefaultValue="DMA_DINC_FIXED" Type="list"><PossibleValue Comment="Disabled" Value="DMA_DINC_FIXED"/><PossibleValue Comment="Enabled" Value="DMA_DINC_INCREMENTED"/></RefParameter>"#;
        let read = |_: &str| Some(Rc::new(Names::parse(xml)));
        let names = Dictionary { ips: vec![("CRC".into(), "x".into()), ("GPDMA1".into(), "x".into())], read: &read };
        let ioc = Ioc::parse("Mcu.IP0=CRC\nMcu.IP1=GPDMA1\nVP_GPDMA1_VS_GPDMACH0.Mode=SIMPLEREQUEST_GPDMACH0\nGPDMA1.SRCINC_GPDMACH0=DMA_SINC_INCREMENTED\nGPDMA1.DESTINC_GPDMACH0=DMA_DINC_INCREMENTED\nNVIC.GPDMA1_Channel0_IRQn=true\\:0\\:0\nRCC.LPTIM1CLockSelectionVirtual=RCC_LPTIM1CLKSOURCE_LSE\nRCC.USART1CLockSelectionVirtual=RCC_USART1CLKSOURCE_HSI\nRCC.AdfClockSelection=RCC_ADF1CLKSOURCE_MSIK\n");
        let say = |line: &str| compare(&ioc, &parse_plan(line).unwrap(), &[], &names).remove(0).1;
        // 0xFFFF default must NOT match wanted 0
        assert!(matches!(say("CRC: Init Value=0"), Verdict::Differs(_)), "{:?}", say("CRC: Init Value=0"));
        assert_eq!(say("CRC: Init Value=65535"), Verdict::Saved);
        // SW GPDMA channel with omitted REQUEST_GPDMACH0 is verified as Saved
        assert_eq!(say("dma SoftWare"), Verdict::Saved);
        assert!(matches!(say("dma SoftWare; Source Address Increment After Transfer=Disabled"), Verdict::Differs(_)));
        // Peripheral clock muxes
        assert_eq!(say("clock lptim1=LSE; usart1=HSI; adf1=MSIK"), Verdict::Saved);
        assert!(matches!(say("clock lptim1=HSI"), Verdict::Differs(w) if w.contains("LSE")));
    }

    #[test]
    fn mode_semaphores_and_peripheral_pin_iomodes_are_verified() {
        let tim_xml = r#"<IP>
            <RefSignal Name="CH1" IOMode="AlternateFunctionPushPull"/>
            <RefSignal Name="BKIN2" IOMode="AlternateFunctionOpenDrain"/>
            <RefParameter Name="Break2State" Comment="BRK2 State" DefaultValue="TIM_BREAK2_DISABLE" Type="list">
                <Condition Expression="Semaphore_output_Channel$IpInstance &amp; !Semaphore_Activate_Break_Input2$IpInstance"/>
                <PossibleValue Comment="Disable" Value="TIM_BREAK2_DISABLE"/><PossibleValue Comment="Enable" Value="TIM_BREAK2_ENABLE"/>
            </RefParameter>
            <RefParameter Name="Break2State" Comment="BRK2 State" DefaultValue="TIM_BREAK2_ENABLE" Type="list">
                <Condition Expression="Semaphore_output_Channel$IpInstance &amp; Semaphore_Activate_Break_Input2$IpInstance"/>
                <PossibleValue Comment="Disable" Value="TIM_BREAK2_DISABLE"/><PossibleValue Comment="Enable" Value="TIM_BREAK2_ENABLE"/>
            </RefParameter>
            <Mode Name="Channel1"><Mode Name="PWM Generation1 CH1"><Semaphore>Semaphore_output_Channel$IpInstance</Semaphore><Signal Name="CH1"/></Mode></Mode>
            <Mode Name="Activate Break Input 2"><Mode Name="Activate-Break-Input-2"><Semaphore>Semaphore_Activate_Break_Input2$IpInstance</Semaphore><Signal Name="BKIN2"/></Mode></Mode>
        </IP>"#;
        let gpio_xml = r#"<IP>
            <RefParameter Name="GPIO_PuPd" Comment="GPIO Pull-up/Pull-down" DefaultValue="GPIO_NOPULL" Type="list">
                <PossibleValue Comment="No pull-up and no pull-down" Value="GPIO_NOPULL"/><PossibleValue Comment="Pull-up" Value="GPIO_PULLUP"/>
            </RefParameter>
            <RefParameter Name="GPIO_PuPdOD" Comment="GPIO Pull-up/Pull-down" DefaultValue="GPIO_PULLUP" Type="list">
                <PossibleValue Comment="No pull-up and no pull-down" Value="GPIO_NOPULL"/><PossibleValue Comment="Pull-up" Value="GPIO_PULLUP"/>
            </RefParameter>
            <RefMode Name="AlternateFunctionPushPull"><Parameter Name="GPIO_PuPd"/></RefMode>
            <RefMode Name="AlternateFunctionOpenDrain"><Parameter Name="GPIO_PuPdOD"/></RefMode>
        </IP>"#;
        let read = |f: &str| Some(Rc::new(Names::parse(if f == "tim" { tim_xml } else { gpio_xml })));
        let names = Dictionary { ips: vec![("TIM1".into(), "tim".into()), ("GPIO".into(), "gpio".into())], read: &read };
        let ioc = Ioc::parse("Mcu.IP0=TIM1\nPE9.Signal=S_TIM1_CH1\nPE9.Mode=PWM Generation1 CH1\nPA0.Signal=TIM1_BKIN2\n");
        let say = |line: &str| compare(&ioc, &parse_plan(line).unwrap(), &[], &names).remove(0).1;
        assert_eq!(say("TIM1: BRK2 State=Disable"), Verdict::Saved);
        assert!(matches!(say("TIM1: BRK2 State=Enable"), Verdict::Differs(_)));
        assert_eq!(say("pin PE9; GPIO Pull-up/Pull-down=No pull-up and no pull-down"), Verdict::Saved);
        assert!(matches!(say("pin PE9; GPIO Pull-up/Pull-down=Pull-up"), Verdict::Differs(_)));
        // Open-drain signal BKIN2 defaults to Pull-up, not No pull-up
        assert_eq!(say("pin PA0; GPIO Pull-up/Pull-down=Pull-up"), Verdict::Saved);
        assert!(matches!(say("pin PA0; GPIO Pull-up/Pull-down=No pull-up and no pull-down"), Verdict::Differs(_)));
    }

    /// ST's own board projects, turned back into plan lines: none of them may be called wrong, and no other choice right.
    #[test]
    fn the_projects_of_st_agree_with_themselves() {
        let Ok(mx) = Mx::find() else { return };
        let boards = std::fs::read_dir(mx.dir.join("db/plugins/boardmanager/boards")).unwrap().flatten().map(|e| e.path());
        let boards: Vec<_> = boards.filter(|p| p.extension().is_some_and(|e| e == "ioc")).collect();
        std::thread::scope(|all| {
            // neighbours have the same chips, so each thread reads few of ST's files
            for part in boards.chunks(boards.len() / 8 + 1) {
                let mx = mx.clone();
                all.spawn(move || agree_with_themselves(mx, part));
            }
        });
    }

    /// Plan lines that say what a file says, and the same lines with something else.
    fn lines_of(ioc: &Ioc, gpio: &Names, dma: &Names, irqs: &[(String, String)]) -> Vec<(String, bool)> {
        let mut out = vec![];
        let signals: Vec<(&str, &str)> = ioc.0.iter().filter_map(|(k, v)| Some((crate::re!(r"^P[A-Z]\d+(_C)?").find(k.strip_suffix(".Signal")?)?.as_str(), v.strip_prefix("S_").unwrap_or(v)))).collect();
        for (i, (pin, signal)) in signals.iter().enumerate() {
            out.push((format!("pin {pin}={signal}"), true));
            // ETH_CLK is a part of ETH_REF_CLK, and a pin has only one EXTI line
            let part = |a: &str, b: &str| a.split('_').all(|a| b.split('_').any(|b| a == b)) || a.contains("XTI");
            let other = signals[(i + 1) % signals.len()].1;
            let shared = ["", "S_"].iter().find_map(|s| ioc.get(&format!("SH.{s}{signal}.0"))).and_then(|v| v.split(',').next());
            out.extend(shared.map(|own| (format!("pin {pin}={own}"), true)));
            out.extend((!part(other, signal) && shared.is_none_or(|own| !part(other, own))).then(|| (format!("pin {pin}={other}"), false)));
            for p in gpio.params.iter().filter(|p| !p.label.is_empty() && p.choices.iter().any(|(_, name)| name == pin_line(ioc, pin, &p.key))) {
                out.extend(p.choices.iter().map(|(l, name)| (format!("pin {pin}; {}={l}", p.label), name == pin_line(ioc, pin, &p.key))));
            }
        }
        for (k, v) in ioc.0.iter().filter(|(k, _)| k.starts_with("Dma.")) {
            let [_, request, _, key] = k.split('.').collect::<Vec<_>>()[..] else { continue };
            for p in dma.params.iter().filter(|p| p.key == key && !p.label.is_empty() && p.choices.iter().any(|(_, name)| name == v)) {
                out.extend(p.choices.iter().map(|(l, name)| (format!("dma {request}; {}={l}", p.label), name == v)));
            }
        }
        for (shown, _) in irqs {
            // a chip with two cores or two sides has two tables
            let same: Vec<&String> = irqs.iter().filter(|(s, _)| s == shown).map(|(_, key)| key).collect();
            let now: Vec<&str> = ioc.0.iter().filter(|(k, v)| k.starts_with("NVIC") && k.split_once('.').is_some_and(|(_, k)| same.iter().any(|s| *s == k)) && v.starts_with("true")).map(|(_, v)| v.as_str()).collect();
            out.push((format!("irq {shown}"), !now.is_empty()));
            if let Some(priority) = now.first().and_then(|v| v.split(':').nth(1)) {
                out.extend([(format!("irq {shown}; priority={priority}"), true), (format!("irq {shown}; priority=1{priority}"), false)]);
            }
        }
        for (key, line) in [("hclk", "RCC.HCLKFreq_Value"), ("sysclk", "RCC.SYSCLKFreq_VALUE"), ("hse", "RCC.HSE_VALUE")] {
            if let Some(mhz) = number(ioc, line).map(|hz| hz / 1e6) {
                out.extend([(format!("clock {key}={mhz}"), true), (format!("clock {key}={}", mhz + 1.0), false)]);
            }
        }
        out
    }

    fn agree_with_themselves(mx: Mx, boards: &[std::path::PathBuf]) {
        let real = Real::new(mx);
        let (mut count, mut bad) = (BTreeMap::new(), vec![]);
        for at in boards {
            let ioc = Ioc::read(at).unwrap();
            let Ok(chip) = real.chip(ioc.text("Mcu.UserName")) else { continue };
            let names = Dictionary { ips: chip.ips.clone(), read: &|file| real.names(file) };
            // CubeMX notes the rate of an SPI in its file
            for ip in all_of(&ioc, crate::re!(r"^SPI\d+$")) {
                if let Some((_, real, Some(noted))) = spi(&ioc, ip).filter(|(_, real, noted)| noted.is_some_and(|n| (real - n).abs() > n * 0.01)) {
                    bad.push(format!("{}: {ip} {real} {noted}", at.display()));
                }
            }
            for ip in all_of(&ioc, crate::re!(r"^(?:FD)?CAN\d*$")) {
                let noted = ["", "Nominal"].iter().find_map(|end| number(&ioc, &format!("{ip}.CalculateBaudRate{end}")));
                if let (Ok((bits, _)), Some(noted)) = (can(&ioc, ip), noted)
                    && (bits.rate() - noted).abs() > noted * 0.01
                {
                    bad.push(format!("{}: {ip} {} {noted}", at.display(), bits.rate()));
                }
            }
            let mut judge = |s: Step, right: bool| {
                let v = names.verdict(&ioc, &s, &chip.irqs);
                let n = count.entry(s.kind.clone()).or_insert((0, 0));
                *n = (n.0 + (v != Verdict::Open) as u32, n.1 + 1);
                if matches!(v, Verdict::Differs(_)) == right && v != Verdict::Open {
                    bad.push(format!("{}: {} -> {v:?}", at.display(), s.line));
                }
            };
            // the security tables of ST's largest chips have thousands of lines of one kind
            for (ip, file) in chip.ips.iter().filter(|(ip, _)| !ip.starts_with("RIF") && !ip.starts_with("GTZC")) {
                let Some(n) = real.names(file).filter(|_| has(&ioc, ip)) else { continue };
                let on = modes_on(&ioc, ip);
                let mut lines: BTreeSet<(String, String, bool)> = BTreeSet::new();
                for f in &n.fields {
                    let good: Vec<&str> = f.choices.iter().filter(|(_, name)| on.contains(name.as_str())).map(|(l, _)| l.as_str()).collect();
                    lines.extend(f.choices.iter().filter(|_| !good.is_empty()).map(|(l, _)| (f.label.clone(), l.clone(), good.contains(&l.as_str()))));
                }
                for p in n.params.iter().filter(|p| !p.label.is_empty()) {
                    let Some(v) = ioc.get(&format!("{ip}.{}", p.key)) else { continue };
                    if p.choices.is_empty() {
                        lines.extend([(p.label.clone(), v.to_string(), true), (p.label.clone(), format!("1{v}"), false)]);
                    } else if p.choices.iter().any(|(_, name)| name == v) {
                        lines.extend(p.choices.iter().map(|(l, name)| (p.label.clone(), l.clone(), name == v)));
                    }
                }
                for (key, val, right) in &lines {
                    if !right && lines.contains(&(key.clone(), val.clone(), true)) {
                        continue; // two lists with the same name
                    }
                    let s = Step { kind: "set".into(), line: format!("{ip}: {key}={val}"), target: ip.clone(), opts: vec![(key.clone(), val.clone())], ..Default::default() };
                    judge(s, *right);
                }
            }
            let n = |ip: &str| names.of(ip).map(|(n, _)| n).unwrap_or_default();
            for (line, right) in lines_of(&ioc, &n("GPIO"), &n("DMA"), &chip.irqs) {
                judge(step(&line), right);
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        for (kind, (sure, all)) in count {
            // ST's lists of pin options differ by kind of pin, so an option of another kind stays open
            assert!(sure * 100 > all * if kind == "pin" { 70 } else { 90 }, "only {sure} of {all} lines of the kind {kind} are decided");
        }
    }

    /// `STM32MX_LOOK=<folder with plans and projects> cargo test the_plans_that -- --ignored --nocapture`
    #[test]
    #[ignore = "looks at real projects"]
    fn the_plans_that_were_done_agree_with_their_files() {
        let real = Real::new(Mx::find().unwrap());
        let folder = std::env::var("STM32MX_LOOK").unwrap();
        let mut count = BTreeMap::new();
        for plan in std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")) {
            let name = plan.file_stem().unwrap().to_string_lossy().into_owned();
            let Ok(ioc) = Ioc::read(&Path::new(&folder).join(&name).join(format!("{name}.ioc"))) else { continue };
            let Ok(steps) = parse_plan(&String::from_utf8_lossy(&std::fs::read(&plan).unwrap())) else { continue };
            let chip = real.chip(ioc.text("Mcu.UserName")).unwrap();
            let names = Dictionary { ips: chip.ips, read: &|file| real.names(file) };
            for (s, v) in compare(&ioc, &steps, &chip.irqs, &names) {
                *count.entry(match v { Verdict::Saved => "saved", Verdict::Open => "open", _ => "differs" }).or_insert(0) += 1;
                if v != Verdict::Saved {
                    println!("{name}: {} -> {v:?}", s.line);
                }
            }
            println!("{name}: {:#?} {:#?}", rates(&ioc, &names), warnings(&ioc, &names));
        }
        println!("{count:?}");
    }

    #[test]
    fn peripheral_clock_mux_verdicts_handle_pll_shorthand_and_aliases() {
        let ioc = Ioc::parse(
            "RCC.FDCANCLockSelection=RCC_FDCANCLKSOURCE_PLL\n\
             RCC.USART1CLockSelection=RCC_USART1CLKSOURCE_HSI\n\
             RCC.LPTIM1CLockSelection=RCC_LPTIM1CLKSOURCE_LSE\n\
             RCC.SPI1CLockSelection=RCC_SPI1CLKSOURCE_CLKP\n\
             RCC.CK48CLockSelection=RCC_USBCLKSOURCE_HSI48\n\
             RCC.ADCCLockSelection=RCC_ADCCLKSOURCE_PLL2\n",
        );
        // PLL<n><letter>, PLL<n>, and PLL (no number = 1) agree with each other
        assert_eq!(of_clock(&ioc, "fdcan", "PLLQ"), Verdict::Saved);
        assert_eq!(of_clock(&ioc, "fdcan", "PLL1Q"), Verdict::Saved);
        assert_eq!(of_clock(&ioc, "fdcan", "PLL1"), Verdict::Saved);
        assert_eq!(of_clock(&ioc, "fdcan", "PLL"), Verdict::Saved);
        assert_eq!(of_clock(&ioc, "fdcan", "PLL2Q"), Verdict::Open);
        assert_eq!(of_clock(&ioc, "adc", "PLL2P"), Verdict::Saved);
        assert_eq!(of_clock(&ioc, "adc", "PLL1P"), Verdict::Open);
        // Plain sources disagreeing with plain sources -> Differs
        assert!(matches!(of_clock(&ioc, "usart1", "HSE"), Verdict::Differs(_)));
        assert!(matches!(of_clock(&ioc, "lptim1", "LSI"), Verdict::Differs(_)));
        assert!(matches!(of_clock(&ioc, "clk48", "HSE"), Verdict::Differs(_)));
        assert_eq!(of_clock(&ioc, "clk48", "HSI48"), Verdict::Saved);
        // Non-plain aliases that do not match -> Open (never false Differs)
        assert_eq!(of_clock(&ioc, "spi1", "PER_CK"), Verdict::Open);
        assert_eq!(of_clock(&ioc, "usart1", "PCLK2"), Verdict::Open);
        assert_eq!(of_clock(&ioc, "fdcan", "HSE"), Verdict::Open);
    }

    #[test]
    fn st_clock_xml_choices_never_falsely_differ() {
        let Ok(mx) = Mx::find() else { return };
        let dir = mx.dir.join("db").join("plugins").join("clock");
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        let attr = |tag: &str, name: &str| -> Option<String> {
            let pat = format!(" {name}=\"");
            let rest = tag.split_once(&pat)?.1;
            Some(rest.split('"').next()?.to_string())
        };
        let (mut checked, mut bad) = (0usize, vec![]);
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e == "xml") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else { continue };
            let mut cur_rp: Option<String> = None;
            for tag in raw.split('<') {
                if tag.starts_with("Element ") && attr(tag, "type").as_deref() == Some("multiplexor") {
                    cur_rp = attr(tag, "refParameter").filter(|rp| {
                        let low = rp.to_lowercase();
                        (low.ends_with("clockselection") || low.ends_with("clockselectionvirtual"))
                            && !low.starts_with("sysclk")
                            && !low.starts_with("pll")
                            && !low.starts_with("rtc")
                    });
                } else if tag.starts_with("/Element") {
                    cur_rp = None;
                } else if tag.starts_with("Input ")
                    && let Some(rp) = &cur_rp
                    && let (Some(sig), Some(rv)) = (attr(tag, "signalId"), attr(tag, "refValue"))
                    && !sig.is_empty()
                    && !rv.is_empty()
                {
                    let low = rp.to_lowercase();
                    let key = low.strip_suffix("clockselectionvirtual").or_else(|| low.strip_suffix("clockselection")).unwrap_or(&low);
                    let ioc = Ioc(vec![(format!("RCC.{rp}"), rv.clone())]);
                    checked += 1;
                    if let Verdict::Differs(why) = of_clock(&ioc, key, &sig) {
                        bad.push(format!("{}: {rp} {sig} vs {rv} -> {why}", path.display()));
                    }
                }
            }
        }
        assert!(checked > 1000 && bad.is_empty(), "checked={checked} bad={bad:#?}");
    }
}
