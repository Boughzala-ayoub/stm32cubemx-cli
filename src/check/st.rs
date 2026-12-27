//! The plan that would make one of ST's own example projects, from its .ioc. Only for measuring how much of them this
//! tool can do and how fast; it is no part of the program.
//!
//! STM32MX_EXAMPLES=<folder of ST's projects> STM32MX_PLANS=<output folder> cargo test plans_of_examples -- --ignored

use super::*;
use crate::{mx::Real, setup::Mx};
use std::{fs, path::Path};

/// What a plan has no line for.
fn gaps(ioc: &Ioc) -> BTreeSet<&'static str> {
    let ip = |form: &str| ioc.0.iter().any(|(k, v)| k.starts_with("Mcu.IP") && regex::Regex::new(form).unwrap().is_match(v));
    let rcc: Vec<&str> = ioc.text("RCC.IPParameters").split(',').collect();
    let any = |form: &str| rcc.iter().any(|p| regex::Regex::new(form).unwrap().is_match(p));
    let mut out = BTreeSet::new();
    out.extend(ip(r"^(THREADX|USBX|FILEX|NETXDUO|LEVELX|TOUCHSENSING|USBPD|GUI_INTERFACE)").then_some("middleware"));
    out.extend(ioc.0.iter().any(|(k, _)| k.starts_with("Mcu.ThirdParty") && k != "Mcu.ThirdPartyNb").then_some("software pack"));
    out.extend(ioc.text("ProjectManager.functionlistsort").contains("-LL-").then_some("LL driver"));
    out.extend(any(r"C[Ll]ockSelection$").then_some("peripheral clock"));
    out.extend(any(r"^PLL[23][MNPQR]$").then_some("PLL2 or PLL3"));
    out.extend((ip("^LINKEDLIST") || ioc.0.iter().any(|(k, _)| k.contains("LINKEDLIST"))).then_some("linked list DMA"));
    out.extend(ip("^LPDMA").then_some("LPDMA"));
    out.extend(ip("^(GTZC|SAU)").then_some("GTZC or SAU"));
    out.extend(ioc.0.iter().any(|(k, _)| k.starts_with("LPBAM_") || k.contains("LPBAMQUEUE.")).then_some("LPBAM"));
    out
}

/// The number behind a name that ST gives in a header of the example, also `(uint32_t)(41 * 37.5 / 100)`.
fn named(folder: &Path, name: &str) -> Option<String> {
    let at = [folder.join("Inc/main.h"), folder.join("Src/main.c"), folder.join("Core/Inc/main.h")];
    let line = regex::Regex::new(&format!(r"(?m)^\s*#define\s+{}\s+(.+?)\s*(?:/[*/].*)?$", regex::escape(name))).ok()?;
    let said = at.iter().filter_map(|p| fs::read(p).ok()).find_map(|t| line.captures(&String::from_utf8_lossy(&t)).map(|m| m[1].to_string()))?;
    let bare = crate::re!(r"\(\s*(?:uint\d+_t|int)\s*\)|[()\s]|(?:\b|\d)[uU][lL]?\b").replace_all(&said, |m: &regex::Captures| m[0].chars().filter(char::is_ascii_digit).collect::<String>()).into_owned();
    if bare.starts_with("0x") || bare.starts_with("0X") {
        return amount(&bare).map(|_| bare);
    }
    let mut parts = crate::re!(r"[-+*/]|[\d.]+|.").find_iter(&bare).map(|m| m.as_str());
    let mut now: f64 = parts.next()?.parse().ok()?;
    while let Some(sign) = parts.next() {
        let by: f64 = parts.next()?.parse().ok()?;
        now = match sign {
            "+" => now + by,
            "-" => now - by,
            "*" => now * by,
            "/" => now / by,
            _ => return None,
        };
    }
    Some(format!("{}", now as i64))
}

/// A name that is there twice in a table needs its heading.
fn full(n: &Names, p: &Param) -> String {
    let twice = n.params.iter().any(|o| o.label == p.label && o.key != p.key && o.under[1] != p.under[1]);
    if twice && !p.under[1].is_empty() { format!("{} > {}", p.under[1], p.label) } else { p.label.clone() }
}

fn plan(ioc: &Ioc, chip: &crate::mx::Chip, names: &Dictionary, folder: &Path, open: &mut Vec<String>) -> Vec<String> {
    let secure = ioc.text("Mcu.ContextProject") == "TrustZoneEnabled";
    let part = Some(ioc.text("Mcu.CPN")).filter(|c| !c.is_empty()).unwrap_or(ioc.text("Mcu.UserName"));
    // some files order the chip without the SMPS converter and are made for the one with it, which has a Q
    let part = if ioc.text("Mcu.Name").ends_with('Q') && !part.trim_end_matches("TR").ends_with('Q') { format!("{}Q", part.trim_end_matches("TR")) } else { part.to_string() };
    let tz = match ioc.text("Mcu.ContextProject") {
        "" => "",
        _ if secure => "; trustzone=on",
        _ => "; trustzone=off",
    };
    let mut out = vec!["practice on".to_string(), format!("new {part}{tz}; mpu=no")];
    let side = |ip: &str| {
        let sides: Vec<&str> = ioc.0.iter().filter(|(k, v)| k.starts_with("Cortex") && k.ends_with(".IPs") && v.split(',').any(|x| x.split(':').next() == Some(ip))).map(|(k, _)| if k.starts_with("CortexM33NS") { "non-secure" } else { "secure" }).collect();
        if let ([one], true) = (&sides[..], secure) { format!("; context={one}") } else { String::new() }
    };
    let ips: Vec<&str> = ioc.0.iter().filter(|(k, _)| k.strip_prefix("Mcu.IP").is_some_and(|n| n.parse::<u32>().is_ok())).map(|(_, v)| v.as_str()).collect();
    for ip in ips.iter().filter(|ip| !crate::re!(r"^(NVIC|LPBAM.*|GPIO|DMA|LINKEDLIST)\d*$").is_match(ip)) {
        let Some((n, _)) = names.of(ip) else {
            open.push(format!("{ip}: no names of ST"));
            continue;
        };
        let gpdma = ip.contains("DMA1") && chip.gpdma;
        let on = modes_on(ioc, ip);
        let mut opts: Vec<String> = vec![];
        // one box with two names, the other one is not on the screen
        let gone = if secure { "Privilege attributes" } else { "Security and Privilege attributes" };
        for f in n.fields.iter().filter(|f| !gpdma && f.label != gone) {
            // one mode under two names, of which the screen shows one: 'Chip Select' and 'Chip Select Port2 NCS'
            let twice = |name: &str| n.fields.iter().take_while(|o| !std::ptr::eq(*o, f)).any(|o| f.label.starts_with(&format!("{} ", o.label)) && o.choices.iter().any(|(_, x)| x == name));
            let good: BTreeSet<&str> = f.choices.iter().filter(|(_, name)| on.contains(name.as_str()) && !twice(name)).map(|(l, _)| l.as_str()).collect();
            for l in good {
                let one = if f.choices.len() == 1 && (*l == f.label || *l == f.choices[0].1) { format!("{}=on", f.label) } else { format!("{}={l}", f.label) };
                if !opts.contains(&one) {
                    opts.push(one);
                }
            }
        }
        let mut late: Vec<String> = vec![];
        for (k, v) in &ioc.0 {
            let Some(own) = k.strip_prefix(ip).and_then(|k| k.strip_prefix('.')) else { continue };
            if own.starts_with("IPParameters") || own.starts_with("VirtualMode") || own.starts_with("Calculate") || gpdma || *ip == "RCC" && own.contains("Freq") {
                continue;
            }
            let (key, end) = own.split_once('-').unwrap_or((own, ""));
            // an older file has 'Period', now a hidden copy of the row 'PeriodNoDither'
            let copy = |p: &&Param| p.key == key && p.label.is_empty() && p.default.starts_with('=');
            let key = if n.params.iter().any(|p| p.key == key && !p.label.is_empty()) { key } else { n.params.iter().filter(copy).map(|p| &p.default[1..]).find(|d| n.params.iter().any(|o| o.key == *d && !o.label.is_empty())).unwrap_or(key) };
            if key != own && ioc.get(&format!("{ip}.{key}")).is_some_and(|_| end.is_empty()) {
                continue; // the row has a line of its own
            }
            if key.contains("OwnAddress") && ioc.text(&format!("{ip}.IPParametersWithoutCheck")).split(',').any(|k| k == own) {
                open.push(format!("{ip}: {key}={v} without a check")); // it goes into the code as it is, not as an address
                continue;
            }
            if ip.starts_with("I2C") && ["Timing", "Timeout"].contains(&key) {
                continue; // CubeMX works it out from the speed and the clock
            }
            if key == "PowerMode" && v == "PWR_SMPS_SUPPLY" && !part.ends_with('Q') && !part.ends_with("QTR") {
                open.push(format!("PWR: {v}: {part} is the variant without SMPS")); // the file names two chips: this one and one with Q
                continue;
            }
            let here: Vec<&Param> = n.params.iter().filter(|p| p.key == key && !p.label.is_empty() && !p.label.starts_with("__")).collect();
            let sure = |p: &&&Param| holds(&p.when, &|a| n.fact_on(ioc, ip, key, a, 2, &on));
            let maybe = |fits: bool| here.iter().find(|p| sure(p).is_none() && (!fits || p.choices.iter().any(|(_, name)| name == v)));
            let Some(p) = here.iter().find(|p| sure(p) == Some(true)).or_else(|| maybe(true)).or_else(|| maybe(false)) else { continue };
            if p.default.starts_with('=') || matches!(n.defaults(ioc, ip, key, 2)[..], [one] if one == v) && end.is_empty() {
                continue; // calculated, or what CubeMX gives by itself
            }
            let val = match p.choices.iter().find(|(_, name)| name == v) {
                Some((label, _)) => label.clone(),
                None if amount(v).is_some() => v.clone(),
                None => match named(folder, v) {
                    Some(number) => number,
                    None => {
                        open.push(format!("{ip}: {}={v}", p.label));
                        continue;
                    }
                },
            };
            // the lines of a rank, or of one of several channels
            let above = if let Some(rank) = ["Rank", "InjectedRank"].iter().find_map(|r| ioc.get(&format!("{ip}.{r}-{end}"))).filter(|_| end.contains('#')) {
                if key.ends_with("Rank") {
                    continue;
                }
                format!("Rank {rank} > ")
            } else if let Some(s) = n.sections.iter().find(|s| !end.is_empty() && s.mode == end && !s.label.is_empty() && !s.label.starts_with("__")) {
                format!("{} > ", s.label)
            } else if let Some(s) = n.sections.iter().find(|s| {
                // 'Polarity Selection' of one input and of the next are two parameters with one name
                let twin = |o: &&Param| o.label == p.label && o.key != p.key && n.sections.iter().any(|t| t.label != s.label && on.contains(t.mode.as_str()) && t.keys.iter().any(|(k, _)| *k == o.key));
                on.contains(s.mode.as_str()) && !s.label.is_empty() && !s.label.starts_with("__") && s.keys.iter().any(|(k, _)| k == key) && n.params.iter().any(|o| twin(&o))
            }) {
                format!("{} > ", s.label)
            } else {
                String::new()
            };
            late.push(format!("{above}{}={val}", if above.is_empty() { full(&n, p) } else { p.label.clone() }));
        }
        if *ip == "RCC" {
            opts.extend(late.into_iter().filter(|l| !l.contains("Clock Mux")));
        } else {
            opts.extend(late);
        }
        if !opts.is_empty() {
            out.push(format!("{ip}: {}{}", opts.join("; "), side(ip)));
        }
    }
    let gpio = names.of("GPIO").map(|(n, _)| n).unwrap_or_default();
    for (k, signal) in &ioc.0 {
        let Some(pin) = k.strip_suffix(".Signal").and_then(|k| crate::re!(r"^P[A-Z]\d+(_C)?").find(k)) else { continue };
        let pin = pin.as_str();
        let shared = ioc.0.iter().find(|(k, _)| k.strip_prefix(&format!("SH.{signal}.")).is_some_and(|n| n.parse::<u32>().is_ok())).and_then(|(_, v)| v.split(',').next());
        let func = shared.unwrap_or(signal).replace("GPXTI", "GPIO_EXTI");
        let mut line = format!("pin {pin}={func}");
        for key in pin_line(ioc, pin, "GPIOParameters").split(',').filter(|k| !k.is_empty()) {
            let v = pin_line(ioc, pin, key);
            match key {
                "GPIO_Label" => line += &format!("; label={}", v.split('[').next().unwrap_or(v).trim()),
                "PinAttribute" => line += if v.ends_with("NS") { "; context=non-secure" } else { "; context=secure" },
                _ => {
                    let p = gpio.params.iter().filter(|p| p.key == key && !p.label.is_empty()).find_map(|p| p.choices.iter().find(|(_, name)| name == v).map(|(l, _)| format!("; {}={l}", p.label)));
                    match p {
                        Some(p) => line += &p,
                        None => open.push(format!("pin {pin}: {key}={v}")),
                    }
                }
            }
        }
        out.push(line);
    }
    // the requests of a GPDMA; the channel itself is the choice of the tool
    for (k, v) in ioc.0.iter().filter(|(k, _)| k.contains("DMA1.REQUEST_")) {
        let (ip, n) = (k.split('.').next().unwrap_or(""), k.rsplit("DMACH").next().unwrap_or(""));
        let Some((request, (names, _))) = v.split_once("_REQUEST_").map(|r| r.1).zip(names.of(ip)) else { continue };
        let mut line = format!("dma {request}");
        let end = format!("_{}CH{n}", ip.trim_end_matches('1'));
        for (k, v) in &ioc.0 {
            let Some(key) = k.strip_prefix(ip).and_then(|k| k.strip_prefix('.')).filter(|k| k.ends_with(&end) && !k.starts_with("REQUEST") && !k.starts_with("IPHANDLE")) else { continue };
            let mut hit = names.params.iter().filter(|p| !p.label.is_empty() && p.key == key);
            match hit.find_map(|p| p.choices.iter().find(|(_, name)| name == v).map(|(l, _)| l.clone()).or(amount(v).map(|_| v.clone())).map(|l| format!("; {}={l}", full(&names, p)))) {
                Some(p) => line += &p,
                None => open.push(format!("{ip}: {key}={v}")),
            }
        }
        out.push(line + &side(ip));
    }
    for (_, v) in ioc.0.iter().filter(|(k, v)| k.contains("DMA1_VS_") && k.ends_with(".Mode") && v.contains("REQUEST")) {
        let n = v.rsplit("DMACH").next().unwrap_or("");
        if !ioc.0.iter().any(|(k, _)| k.contains("DMA1.REQUEST_") && k.ends_with(&format!("DMACH{n}"))) {
            open.push(format!("GPDMA channel {n} without a request: {v}")); // started by the program
        }
    }
    for (k, _) in ioc.0.iter().filter(|(k, _)| k.starts_with("Dma.") && k.ends_with(".Instance")) {
        let request = k.split('.').nth(1).unwrap_or("");
        let dma = names.of("DMA").map(|(n, _)| n).unwrap_or_default();
        let opts: String = ioc.0.iter().filter_map(|(l, v)| {
            let key = l.strip_prefix(k.strip_suffix("Instance")?)?;
            let p = dma.params.iter().find(|p| p.key == key && !p.label.is_empty())?;
            Some(format!("; {}={}", p.label, p.choices.iter().find(|(_, name)| name == v)?.0))
        }).collect();
        out.push(format!("dma {request}{opts}"));
    }
    for (k, v) in ioc.0.iter().filter(|(k, v)| k.starts_with("NVIC") && k.ends_with("_IRQn") && v.starts_with("true")) {
        let (table, key) = k.split_once('.').unwrap_or_default();
        let priority = v.split(':').nth(1).unwrap_or("0");
        let own = crate::re!(r"^(BusFault|DebugMonitor|HardFault|MemoryManagement|NonMaskableInt|PendSV|SVCall|UsageFault|SecureFault)_IRQn$").is_match(key);
        let quiet = own && priority == "0" || key == "SysTick_IRQn" && priority == "15" || key.contains("DMA") && !key.starts_with("DMA2D") && priority == "0";
        let Some((shown, _)) = chip.irqs.iter().find(|(_, name)| name == key).filter(|_| !quiet) else { continue };
        let context = if !secure { "" } else if table == "NVIC2" || table.ends_with("NS") { "; context=non-secure" } else { "; context=secure" };
        out.push(format!("irq {shown}; priority={priority}{context}"));
        if !own && v.split(':').nth(7) == Some("false") {
            open.push(format!("irq {shown}: without the call of the HAL handler"));
        }
    }
    for f in ioc.text("ProjectManager.functionlistsort").split(',').map(|f| f.split('-').collect::<Vec<_>>()).filter(|f| f.get(3) == Some(&"true")) {
        open.push(format!("{}: without the call in main()", f[1]));
    }
    let f = |key: &str| number(ioc, key).map(|hz| hz / 1e6);
    let mut clock = vec![];
    if ioc.0.iter().any(|(_, v)| v == "RCC_OSC_IN") {
        clock.extend(f("RCC.HSE_VALUE").map(|v| format!("hse={v}")));
    }
    if let Some(src) = ioc.get("RCC.PLLSourceVirtual").and_then(|s| s.rsplit('_').next()) {
        clock.push(format!("pll={src}"));
    }
    if let Some(src) = ioc.get("RCC.SYSCLKSource").and_then(|s| s.rsplit('_').next()) {
        clock.push(format!("source={}", if src == "PLLCLK" { "PLL" } else { src }));
    }
    clock.extend(f("RCC.SYSCLKFreq_VALUE").map(|v| format!("sysclk={v}")));
    clock.extend(f("RCC.HCLKFreq_Value").map(|v| format!("hclk={v}")));
    if let Some(rtc) = ioc.get("RCC.RTCClockSelection").and_then(|s| s.rsplit('_').next()) {
        clock.push(format!("rtc={rtc}"));
    }
    if !clock.is_empty() {
        out.push(format!("clock {}", clock.join("; ")));
    }
    out
}

#[test]
#[ignore = "writes the plans of ST's examples, for measuring"]
fn plans_of_examples() {
    let (from, to) = (std::env::var("STM32MX_EXAMPLES").unwrap(), std::path::PathBuf::from(std::env::var("STM32MX_PLANS").unwrap()));
    let mut all = vec![];
    let mut folders = vec![std::path::PathBuf::from(&from)];
    while let Some(folder) = folders.pop() {
        for at in fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()) {
            if at.is_dir() { folders.push(at) } else if at.extension().is_some_and(|e| e == "ioc") { all.push(at) }
        }
    }
    all.sort();
    fs::create_dir_all(&to).unwrap();
    let real = Real::new(Mx::find().unwrap());
    let mut index = vec![];
    for (i, at) in all.iter().enumerate() {
        let ioc = Ioc::read(at).unwrap();
        let name = format!("e{:03}", i + 1);
        let mut open = vec![];
        let lines = by_chip_of(&real, &ioc, |chip, names| plan(&ioc, chip, names, at.parent().unwrap(), &mut open));
        // our own plan must agree with the file it was made from
        let steps = crate::text::parse_plan(&lines.join("\n")).unwrap();
        let wrong: Vec<String> = by_chip(Some(&real), &ioc, |irqs, names| compare(&ioc, &steps, irqs, names)).into_iter().filter_map(|(s, v)| if let Verdict::Differs(why) = v { Some(format!("{} -> {why}", s.line)) } else { None }).collect();
        fs::write(to.join(format!("{name}.txt")), lines.join("\n") + "\n").unwrap();
        index.push(serde_json::json!({"name": name, "ioc": at, "chip": ioc.text("Mcu.UserName"), "lines": lines.len(), "gaps": gaps(&ioc), "open": open, "wrong": wrong}));
    }
    fs::write(to.join("index.json"), serde_json::to_string_pretty(&index).unwrap()).unwrap();
}

fn by_chip_of<T>(w: &Real, ioc: &Ioc, job: impl FnOnce(&crate::mx::Chip, &Dictionary) -> T) -> T {
    let chip = w.chip(ioc.text("Mcu.UserName")).unwrap_or_default();
    job(&chip, &Dictionary { ips: chip.ips.clone(), read: &|file| w.names(file) })
}
