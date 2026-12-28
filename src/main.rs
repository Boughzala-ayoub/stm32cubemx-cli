//! `stm32mx`: configure STM32CubeMX from one text plan, in its own window. Every answer is JSON.

mod check;
mod compile;
mod learn;
mod mx;
mod runner;
mod session;
mod setup;
mod text;

use check::Verdict;
use mx::{Act, El, Real, World, first};
use runner::{Runner, Stop};
use serde_json::{Value, json};
use session::Session;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};
use text::{Ioc, norm};

const HELP: &str = "stm32mx: configure STM32CubeMX from one text plan, in its own window.

  stm32mx run <plan.txt | - | \"line\" \"line\"...> [--seconds 60]   do a plan; it starts CubeMX when needed
  stm32mx run continue                                          go on with a plan that is not finished
  stm32mx answer \"<choice>\" --question <id> --words \"<what the user wrote>\"   answer an open question, then go on
  stm32mx status                                                what is open, what is left, open question
  stm32mx open <file.ioc>                                       open a project
  stm32mx check <file.ioc> [plan.txt]                           what a saved project really holds; needs no window
  stm32mx doctor                                                what is installed, what was learned
  stm32mx install                                               give the AI apps on this computer the skill

By hand, for what a plan cannot do:
  stm32mx look [words] [--tables]                               numbered list of what is on screen
  stm32mx click <number | \"text\"> [--double | --right]
  stm32mx type \"text\"      stm32mx keys ctrl+s
  stm32mx scroll <number> <ticks>      stm32mx drag <x> <y> <x2> <y2>
  stm32mx shot <file.png>";

type Out = Result<Value, String>;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = if args.is_empty() { "help".into() } else { args.remove(0) };
    let out = match cmd.as_str() {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        "--version" | "-V" | "version" => {
            println!("stm32mx {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        "install" => setup::install().map(|files| json!({"status": "ok", "skill": files, "next": "Start a new session in your AI app and ask for an STM32 project."})),
        "check" => check(&args),
        // these two only tell, so they do not wait for a command that works
        "doctor" => doctor(alone(0).is_ok()),
        "status" => alone(0).map_or_else(|_| Ok(at_work(&Session::load())), |_lock| command(&cmd, args)),
        _ => alone(10).and_then(|_lock| command(&cmd, args)),
    };
    let out = out.unwrap_or_else(|e| json!({"status": "error", "error": e}));
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    if ["ok", "applied", "already_set"].contains(&out["status"].as_str().unwrap_or("")) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// One command at a time. The system frees the lock when the command ends, however it ends.
fn alone(wait: u64) -> Result<File, String> {
    let at = setup::folder();
    let file = fs::create_dir_all(&at).and_then(|_| File::create(at.join("lock"))).map_err(|e| format!("{}: {e}", at.display()))?;
    let end = Instant::now() + Duration::from_secs(wait);
    while file.try_lock().is_err() {
        if Instant::now() > end {
            return Err("Another stm32mx command is still working in CubeMX. Wait for it to end.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(file)
}

fn at_work(s: &Session) -> Value {
    let left: Vec<&str> = s.rest.iter().flat_map(|(r, _)| r.iter().map(|s| s.line.as_str())).collect();
    json!({"status": "ok", "now": "Another stm32mx command is working in CubeMX at the moment.", "file": s.ioc, "left_to_do": left, "practice": s.practice})
}

/// Take `--name value` out of the arguments.
fn option(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

fn flag(args: &mut Vec<String>, name: &str) -> bool {
    let n = args.len();
    args.retain(|a| a != name);
    args.len() < n
}

fn command(cmd: &str, mut args: Vec<String>) -> Out {
    let known = ["run", "answer", "open", "status", "look", "click", "type", "keys", "scroll", "drag", "shot"];
    if !known.contains(&cmd) {
        return Err(format!("There is no command '{cmd}'.\n{HELP}"));
    }
    let mut seconds = option(&mut args, "--seconds").map_or(Ok(60.0), |s| s.parse::<f64>().map_err(|_| "--seconds needs a number."))?;
    let plan = match cmd {
        "run" => read_plan(&args)?,
        "open" => format!("open {}", args.first().ok_or("Which file? stm32mx open C:/work/demo/demo.ioc")?),
        _ => String::new(),
    };
    if cmd == "run" && norm(&plan) != "continue" {
        text::parse_plan(&plan)?; // a mistake in the plan is said before CubeMX is started
    }
    let mut s = Session::load();
    let mut w = Real::new(setup::Mx::find()?);
    if !w.connect()? {
        if cmd == "status" {
            return Ok(json!({"status": "ok", "cubemx": "not running", "next": "stm32mx run starts it."}));
        }
        if !["run", "open"].contains(&cmd) {
            return Err("CubeMX is not running. stm32mx run starts it.".into());
        }
        let begun = Instant::now();
        w.start()?;
        seconds = (seconds - begun.elapsed().as_secs_f64()).max(10.0);
    }
    if s.token != w.token() {
        s.pending = None; // its dialog went away with the old CubeMX
    }
    match cmd {
        "run" | "open" => run(&mut w, s, &plan, seconds),
        "answer" => {
            let words = option(&mut args, "--words").unwrap_or_default();
            let about = option(&mut args, "--question").unwrap_or_default();
            let (ask, chosen, source) = session::check_answer(&s, args.first().map_or("", |a| a), &words, &about)?;
            let mut r = Runner::new(&mut w, s);
            let done = r.answered(&ask, &chosen, source, &words);
            let s = std::mem::take(&mut r.s);
            s.save();
            if let (Err(Stop::Ask), Some(ask)) = (&done, &s.pending) {
                return Ok(ask.show()); // the dialog has changed since the question
            }
            done.map_err(said)?;
            let change = ask.kind == "audit" && !chosen.starts_with("proceed");
            if change || s.rest.is_none() {
                w.sign("", false, 1); // nobody waits for an answer any more
            }
            if change {
                return Ok(json!({"status": "ok", "next": "No code was generated. Send the lines that change these settings, then the save line and build."}));
            }
            if s.rest.is_none() {
                return Ok(json!({"status": "ok"}));
            }
            run(&mut w, s, "continue", seconds)
        }
        "status" => {
            let snap = w.snap("", false).ok_or("CubeMX does not react at the moment.")?;
            let left: Vec<&str> = s.rest.iter().flat_map(|(r, _)| r.iter().map(|s| s.line.as_str())).collect();
            let mut out = json!({"status": "ok", "project": snap.main().map(|m| &m.title), "dialogs": snap.dialogs().iter().map(|d| &d.title).collect::<Vec<_>>(), "file": s.ioc, "left_to_do": left, "practice": s.practice});
            if let Some(ask) = &s.pending {
                out["open_question"] = ask.show();
            }
            Ok(out)
        }
        "shot" => {
            let at = args.first().ok_or("Where to? stm32mx shot window.png")?;
            fs::write(at, w.png().ok_or("CubeMX gave no picture of its window.")?).map_err(|e| format!("{at}: {e}"))?;
            Ok(json!({"status": "ok", "file": std::path::absolute(at).unwrap_or_default()}))
        }
        "look" => look(&mut w, s, args),
        _ => by_hand(&mut w, s, cmd, args),
    }
}

/// A saved project: its real rates, what looks wrong, and how it differs from a plan. Nothing is opened or changed.
fn check(args: &[String]) -> Out {
    let at = args.first().ok_or("Which file? stm32mx check C:/work/demo/demo.ioc [plan.txt]")?;
    let ioc = Ioc::read(Path::new(at))?;
    let part = ioc.text("Mcu.UserName");
    if part.is_empty() {
        return Err(format!("{at} is not a project of CubeMX: it names no chip."));
    }
    let steps = if args.len() > 1 { text::parse_plan(&read_plan(&args[1..])?)? } else { vec![] };
    let real = setup::Mx::find().ok().map(Real::new);
    let (lines, rates, mut doubts) = check::by_chip(real.as_ref(), &ioc, |irqs, names| (check::compare(&ioc, &steps, irqs, names), check::rates(&ioc, names), check::warnings(&ioc, names)));
    let of = |wanted: fn(&Verdict) -> bool| lines.iter().filter(move |(_, v)| wanted(v));
    let differs: Vec<String> = of(|v| matches!(v, Verdict::Differs(_))).map(|(s, v)| if let Verdict::Differs(why) = v { format!("{} ({why})", s.line) } else { s.line.clone() }).collect();
    let open: Vec<&str> = of(|v| *v == Verdict::Open).map(|(s, _)| s.line.as_str()).collect();
    // CubeMX writes .mxproject at the end of each code generation
    let folder = Path::new(at).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let when = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let fresh = when(&folder.join(".mxproject")).zip(when(Path::new(at))).is_some_and(|(code, ioc)| code + Duration::from_secs(2) >= ioc);
    if fresh {
        doubts.extend(compile::doubts(&compile::code(folder), &ioc));
    }
    let mut next = vec![];
    if real.is_none() {
        next.push("STM32CubeMX was not found on this computer. Its files have the names of the settings, so most settings of a plan stay under not_verified.");
    }
    if !differs.is_empty() {
        next.push("Open the project (stm32mx open) and send the lines under differs with a save line, unless they were changed on purpose.");
    }
    if !fresh {
        next.push("There is no code that is as new as this file: open the project, then stm32mx run build.");
    }
    let mut out = json!({"status": if !differs.is_empty() { "differs" } else if !doubts.is_empty() { "doubts" } else { "ok" }, "file": at, "chip": part, "rates": rates, "doubts": doubts});
    if !steps.is_empty() {
        out["compared"] = json!(lines.len());
        out["differs"] = json!(differs);
        out["not_verified"] = json!(open);
        out["note"] = json!(if open.is_empty() { check::NOTE.into() } else { format!("{}{}", check::NOTE, check::OPEN) });
    }
    out["next"] = json!(next);
    Ok(out)
}

/// A file, `-` for the standard input, or the lines themselves.
fn read_plan(args: &[String]) -> Result<String, String> {
    let raw = match args {
        [] => return Err("Which plan? stm32mx run plan.txt".into()),
        [one] if one == "-" => {
            let mut raw = vec![];
            std::io::stdin().read_to_end(&mut raw).map_err(|e| e.to_string())?;
            raw
        }
        [one] if Path::new(one).is_file() => fs::read(one).map_err(|e| format!("{one}: {e}"))?,
        [one] if one.to_lowercase().ends_with(".txt") && !one.contains('\n') => return Err(format!("File not found: {one}")),
        lines => return Ok(lines.join("\n")),
    };
    // PowerShell writes UTF-16 or a mark in front
    let wide = |from: fn([u8; 2]) -> u16| String::from_utf16_lossy(&raw[2..].as_chunks().0.iter().map(|c| from(*c)).collect::<Vec<_>>());
    Ok(match raw.as_slice() {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(&raw).trim_start_matches('\u{feff}').into(),
    })
}

fn said(stop: Stop) -> String {
    match stop {
        Stop::Fail(why) => why,
        Stop::Interrupted | Stop::Busy => "The user is working in the CubeMX window, so nothing was clicked. Try again in a moment.".into(),
        Stop::Ask => "CubeMX asks something: stm32mx status".into(),
        Stop::Later => "CubeMX is still working: stm32mx run continue".into(),
        Stop::Gone(_) => "CubeMX is no longer running or does not react.".into(),
    }
}

fn run(w: &mut Real, s: Session, plan: &str, seconds: f64) -> Out {
    let begun = Instant::now();
    let mut r = Runner::new(w, s);
    if let Some(ask) = r.s.pending.clone()
        && !r.answered_in_window(&ask).map_err(said)?
    {
        return Ok(ask.show());
    }
    let done = r.run(plan, seconds);
    let mut out = r.answer(done, begun.elapsed().as_secs_f64());
    let words = if norm(plan) == "continue" { r.s.all.iter().map(|s| s.line.clone()).collect::<Vec<_>>().join("\n") } else { plan.into() };
    let new: Vec<String> = learn::traps(&words, &r.chip_name()).iter().map(learn::Lesson::brief).filter(|t| !r.s.shown_traps.contains(t)).take(3).collect();
    if !new.is_empty() {
        r.s.shown_traps.extend(new.clone());
        out["known_traps"] = json!(new);
    }
    r.s.save();
    Ok(out)
}

fn line(i: usize, e: &El) -> String {
    let mut t = format!("{i} {} \"{}\"", e.role, first(&[&e.name, &e.row_label]));
    if !e.value.is_empty() && e.value != e.name {
        t += &format!(" = {}", e.value.chars().take(120).collect::<String>());
    }
    if !e.checked_state.is_empty() {
        t += &format!(" ticked={}", e.checked_state);
    }
    if e.is("selected") {
        t += " (selected)";
    }
    if !e.is("enabled") {
        t += " (greyed out)";
    }
    if e.is("hidden") {
        t += " (scrolled out of view)";
    }
    t + &format!(" @{},{}", e.rect.cx(), e.rect.cy())
}

fn look(w: &mut Real, mut s: Session, mut args: Vec<String>) -> Out {
    let tables = flag(&mut args, "--tables");
    let want = norm(&args.join(" "));
    let snap = w.snap("", tables).ok_or("CubeMX does not react at the moment.")?;
    let hit = |e: &&El| want.is_empty() && !(e.name.is_empty() && e.value.is_empty() && e.row_label.is_empty()) || !want.is_empty() && [&e.name, &e.value, &e.row_label].iter().any(|t| norm(t).contains(&want));
    s.elements = snap.elements.iter().filter(hit).cloned().collect();
    let lines: Vec<String> = s.elements.iter().enumerate().take(150).map(|(i, e)| line(i + 1, e)).collect();
    let more = s.elements.len().saturating_sub(150);
    let mut out = json!({"status": "ok", "windows": snap.windows.iter().map(|w| &w.title).collect::<Vec<_>>(), "elements": lines});
    if more > 0 {
        out["more"] = json!(format!("{more} more: give words to look for."));
    }
    if tables {
        let rows = |t: &mx::Table| json!({"columns": t.headers, "rows": t.rows.iter().map(|r| r.iter().map(|c| c.read()).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>()});
        out["tables"] = snap.tables.iter().map(rows).collect();
    }
    s.save();
    Ok(out)
}

/// The element that a number of the last `look`, or a text, stands for: as it is on screen now.
fn target(w: &mut dyn World, s: &Session, what: &str) -> Result<El, String> {
    let now = w.snap("", false).ok_or("CubeMX does not react at the moment.")?.elements;
    if let Some(old) = what.parse::<usize>().ok().and_then(|i| s.elements.get(i.wrapping_sub(1))) {
        let same = now.iter().filter(|e| (&e.role, &e.name, &e.row_label) == (&old.role, &old.name, &old.row_label));
        let near = same.min_by_key(|e| (e.rect.cx() - old.rect.cx()).abs() + (e.rect.cy() - old.rect.cy()).abs());
        // at the place of a hidden one is something else
        return near.filter(|e| !e.is("hidden")).cloned().ok_or(format!("Number {what} is not in view now: stm32mx look"));
    }
    let hits: Vec<&El> = now.iter().filter(|e| norm(&e.name) == norm(what)).collect();
    match hits[..] {
        [one] if !one.is("hidden") => Ok(one.clone()),
        [_] => Err(format!("'{what}' is not in view now: stm32mx look")),
        [] => Err(format!("Nothing on screen is called '{what}': stm32mx look")),
        _ => Err(format!("'{what}' is there {} times. Run stm32mx look \"{what}\" and click its number.", hits.len())),
    }
}

fn by_hand(w: &mut Real, s: Session, cmd: &str, mut args: Vec<String>) -> Out {
    if let Some(ask) = &s.pending {
        return Ok(ask.show());
    }
    let (double, right) = (flag(&mut args, "--double"), flag(&mut args, "--right"));
    let one = args.first().cloned().ok_or(format!("stm32mx {cmd} needs more words: stm32mx help"))?;
    let num = |i: usize| args.get(i).and_then(|a| a.parse::<i32>().ok()).ok_or(format!("stm32mx {cmd} needs numbers: stm32mx help"));
    let act = match cmd {
        "click" => {
            let e = target(w, &s, &one)?;
            Act::Click { x: e.rect.cx(), y: e.rect.cy(), clicks: 1 + double as u32, right }
        }
        "scroll" => {
            let ticks = num(1)?;
            let e = target(w, &s, &one)?;
            Act::Scroll { x: e.rect.cx(), y: e.rect.cy(), ticks }
        }
        "drag" => Act::Drag { x: num(0)?, y: num(1)?, x2: num(2)?, y2: num(3)? },
        "type" => Act::Type(args.join(" ")),
        _ => Act::Keys(one.clone()),
    };
    w.sign(&format!("AI is working here:  {cmd} {}", args.join(" ")), false, 5);
    w.act(&act)?;
    w.sleep(0.1);
    w.idle(5.0);
    let snap = w.snap("", false).ok_or("CubeMX does not react at the moment.")?;
    Ok(json!({"status": "ok", "project": snap.main().map(|m| &m.title), "dialogs": snap.dialogs().iter().map(|d| &d.title).collect::<Vec<_>>()}))
}

fn doctor(free: bool) -> Out {
    let mx = setup::Mx::find();
    // a second one may not reach for a CubeMX that is just being started
    let running = mx.as_ref().ok().cloned().filter(|_| free).map(|m| Real::new(m).connect());
    let tools: serde_json::Map<String, Value> = compile::tools().into_iter().map(|(n, p)| (n.into(), p.map_or(json!("not found"), |p| json!(p)))).collect();
    let packages = fs::read_dir(setup::home().join("STM32Cube").join("Repository")).into_iter().flatten().flatten();
    let packages: Vec<String> = packages.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("STM32Cube_FW_") && !n.ends_with(".zip")).collect();
    let mut next = vec![];
    if mx.is_err() {
        next.push("Install STM32CubeMX from st.com, or set STM32MX_HOME to its folder.");
    }
    if tools.values().any(|t| t == "not found") {
        next.push("The compiler is missing: install STM32CubeCLT from st.com. Without it no project can be checked for errors and warnings.");
    }
    Ok(json!({
        "status": if next.is_empty() { "ok" } else { "not_ready" },
        "version": env!("CARGO_PKG_VERSION"),
        "cubemx": match &mx { Ok(m) => json!(m.exe), Err(e) => json!(e) },
        "running": match running { Some(Ok(on)) => json!(on), Some(Err(e)) => json!(e), None if !free => json!("another stm32mx command is working in it"), None => json!(false) },
        "compiler": tools,
        "firmware_packages": packages,
        "next": next,
        "learned": learn::report(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_read_however_the_shell_wrote_it() {
        let own = session::tests::own_folder();
        let at = own.0.join("plan.txt");
        let arg = [at.to_string_lossy().into_owned()];
        let wide: Vec<u8> = "\u{feff}pin PA5\nsave".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for raw in [b"pin PA5\nsave".to_vec(), "\u{feff}pin PA5\nsave".as_bytes().to_vec(), wide] {
            fs::write(&at, raw).unwrap();
            assert_eq!(read_plan(&arg).unwrap(), "pin PA5\nsave");
        }
        assert_eq!(read_plan(&["pin PA5".into(), "save".into()]).unwrap(), "pin PA5\nsave");
        assert!(read_plan(&["nope.txt".into()]).unwrap_err().contains("not found"));
    }

    #[test]
    fn options_are_taken_out_of_the_arguments() {
        let mut args: Vec<String> = ["proceed", "--words", "yes do it", "--double"].map(String::from).to_vec();
        assert_eq!(option(&mut args, "--words").unwrap(), "yes do it");
        assert!(flag(&mut args, "--double") && !flag(&mut args, "--double") && args == ["proceed"]);
    }
}
