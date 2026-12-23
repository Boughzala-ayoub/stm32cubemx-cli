//! Compile a generated project and count every error and warning. Nothing is downloaded or installed.

use crate::{mx::quiet, setup::which, text::Ioc};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Finding {
    pub kind: &'static str,
    #[serde(rename = "where")]
    pub at: String,
    pub what: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Built {
    /// Not one error and not one warning.
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub found: Vec<Finding>,
    pub fixed: Vec<String>,
    pub elf: Vec<String>,
    pub memory: Vec<String>,
}

/// Every different error and warning in the output of CMake, GCC and the linker.
pub fn findings(output: &str, root: &str) -> Vec<Finding> {
    let root = format!("{}/", root.replace('\\', "/").trim_end_matches('/'));
    let (mut out, mut seen, mut linker) = (vec![], BTreeSet::new(), String::new());
    for text in output.lines().map(str::trim) {
        let mut f = if let Some(hit) = crate::re!(r"(?i)(?:^|[:\s])(?:fatal )?(error|warning): (.+)$").captures(text) {
            let at = crate::re!(r"^((?:[A-Za-z]:)?[^:]+):(\d+):").captures(text).map_or(String::new(), |m| {
                let file = m[1].replace('\\', "/");
                format!("{}:{}", file.strip_prefix(&root).unwrap_or(&file), &m[2])
            });
            Finding { kind: if hit[1].eq_ignore_ascii_case("error") { "error" } else { "warning" }, at, what: hit[2].trim().into() }
        } else if crate::re!(r"undefined reference to|will not fit in region|region `?\w+'? overflowed|multiple definition of|CMake (?:Error|Warning)").is_match(text) {
            let what: String = text.chars().skip(text.chars().count().saturating_sub(300)).collect();
            Finding { kind: if text.contains("CMake Warning") { "warning" } else { "error" }, at: String::new(), what }
        } else {
            // what the linker says itself, without the word "error"
            if let Some(hit) = crate::re!(r"\bld(?:\.exe)?:\s*(.+[^:\s])$").captures(text) {
                linker = hit[1].into();
            }
            continue;
        };
        if !linker.is_empty() && crate::re!(r"^ld returned \d+ exit status").is_match(&f.what) && !out.iter().any(|o: &Finding| o.kind == "error") {
            f.what = linker.clone(); // "ld returned 1" alone does not say what is wrong
        }
        f.what = f.what.chars().take(300).collect();
        if seen.insert(f.clone()) {
            out.push(f);
        }
    }
    out.sort_by_key(|f| f.kind);
    out
}

/// Folders where ST's own packages put cmake, ninja and the compiler.
fn st_folders() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = env::var_os("STM32CLT_PATH").map(PathBuf::from).into_iter().collect();
    for base in ["C:/ST", "/opt/st", "/opt/ST"] {
        roots.extend(fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("stm32cubeclt"))));
    }
    roots.sort();
    roots.iter().rev().flat_map(|r| ["GNU-tools-for-STM32/bin", "CMake/bin", "CMake/CMake.app/Contents/bin", "Ninja/bin"].map(|p| r.join(p))).filter(|p| p.is_dir()).collect()
}

/// The three programs a build needs; None for one that is not installed.
pub fn tools() -> Vec<(&'static str, Option<PathBuf>)> {
    let st = st_folders();
    ["cmake", "ninja", "arm-none-eabi-gcc"]
        .into_iter()
        .map(|n| (n, which(n).or_else(|| st.iter().flat_map(|d| [d.join(n), d.join(format!("{n}.exe"))]).find(|p| p.is_file()))))
        .collect()
}

/// GCC 10 and older stop at the word READONLY. ST's comment in these files says to remove it there.
fn fit_linker_scripts(folder: &Path, version: &str) -> Vec<String> {
    if !version.split('.').next().and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v < 11) {
        return vec![];
    }
    let mut changed = vec![];
    for ld in files(folder).into_iter().filter(|p| p.extension().is_some_and(|e| e == "ld")) {
        let Ok(text) = fs::read(&ld).map(|raw| String::from_utf8_lossy(&raw).into_owned()) else { continue };
        // only the lines on which ST itself says so
        let fixed = crate::re!(r#"(?m)^(\s*\.\w[\w.]*\s*)\(READONLY\)(\s*:[^\r\n]*READONLY\W+keyword is only supported in GCC\s?11)"#).replace_all(&text, "$1$2");
        if fixed != text && fs::write(&ld, fixed.as_bytes()).is_ok() {
            changed.push(format!("{}: (READONLY) removed, because GCC {version} does not know it", short(&ld, folder)));
        }
    }
    changed
}

fn short(path: &Path, folder: &Path) -> String {
    path.strip_prefix(folder).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Every file below a folder.
pub fn files(folder: &Path) -> Vec<PathBuf> {
    let (mut out, mut todo) = (vec![], vec![folder.to_path_buf()]);
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(t) if t.is_file() => out.push(e.path()),
                _ => {} // a link could lead in a circle
            }
        }
    }
    out
}

/// Run a program to its end. None when the time is over; it is stopped then.
fn run(cmd: &mut Command, seconds: f64) -> Result<Option<(bool, String)>, String> {
    let mut child = quiet(cmd).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{}: {e}", cmd.get_program().to_string_lossy()))?;
    let read = |mut from: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut raw = vec![];
            let _ = from.read_to_end(&mut raw);
            String::from_utf8_lossy(&raw).into_owned()
        })
    };
    let (out, err) = (child.stdout.take().map(|s| read(Box::new(s))), child.stderr.take().map(|s| read(Box::new(s))));
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    let code = loop {
        if let Some(code) = child.try_wait().map_err(|e| e.to_string())? {
            break code;
        }
        if Instant::now() > end {
            let _ = child.kill();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    Ok(Some((code.success(), [out, err].into_iter().flatten().filter_map(|t| t.join().ok()).collect())))
}

/// Build everything from zero with the project's own CMake files.
pub fn project(folder: &Path, seconds: f64) -> Result<Built, String> {
    let found_tools = tools();
    let missing: Vec<&str> = found_tools.iter().filter(|(_, p)| p.is_none()).map(|(n, _)| *n).collect();
    if !missing.is_empty() {
        return Err(format!("Not compiled: {} not found on this computer. Ask the user before installing anything.", missing.join(", ")));
    }
    if !folder.join("CMakeLists.txt").is_file() {
        return Err(format!("Not compiled: {} has no CMakeLists.txt. Generate with the plan line: toolchain CMake.", folder.display()));
    }
    let mut path: Vec<PathBuf> = found_tools.iter().filter_map(|(_, p)| p.as_ref()?.parent().map(Path::to_path_buf)).collect();
    path.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    let path = env::join_paths(path).map_err(|e| e.to_string())?;
    let tool = |name: &str, args: &[&str]| {
        let exe = found_tools.iter().find(|(n, _)| *n == name).and_then(|(_, p)| p.clone()).unwrap_or(name.into());
        let mut c = Command::new(exe);
        c.args(args).current_dir(folder).env("PATH", &path);
        c
    };
    let version = run(&mut tool("arm-none-eabi-gcc", &["-dumpfullversion"]), 30.0)?.map_or(String::new(), |(_, v)| v.trim().to_string());
    let fixed = fit_linker_scripts(folder, &version);
    let first: &[&str] = if folder.join("CMakePresets.json").is_file() { &["--preset", "Debug", "--fresh"] } else { &["--fresh", "-S", ".", "-B", "build/Debug", "-G", "Ninja", "-DCMAKE_BUILD_TYPE=Debug"] };
    let (started, mut log, mut good) = (SystemTime::now(), String::new(), true);
    for args in [first, &["--build", "build/Debug", "--clean-first"]] {
        let (ok, said) = run(&mut tool("cmake", args), seconds)?.ok_or(format!("The compiler did not finish within {seconds} s."))?;
        log += &said;
        good = ok;
        if !ok {
            break;
        }
    }
    let mut found = findings(&log, &folder.to_string_lossy());
    let error = |what: &str| Finding { kind: "error", at: String::new(), what: what.into() };
    if !good && !found.iter().any(|f| f.kind == "error") {
        let end: String = log.trim().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
        found.insert(0, error(if end.is_empty() { "cmake stopped without a word" } else { &end }));
    }
    let new = |p: &PathBuf| fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t + Duration::from_secs(2) > started);
    // TrustZone makes two, in folders of their own
    let elf: Vec<String> = files(folder).iter().filter(|p| p.extension().is_some_and(|e| e == "elf") && new(p)).map(|p| short(p, folder)).collect();
    if found.is_empty() && elf.is_empty() {
        found.push(error("The build ended without an .elf file."));
    }
    let count = |kind: &str| found.iter().filter(|f| f.kind == kind).count();
    let memory = crate::re!(r"(?m)^\s*\w+:\s+[1-9]\d* \w+\s+\d+ \w+\s+[\d.]+%\r?$").find_iter(&log).map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    Ok(Built { ok: found.is_empty(), errors: count("error"), warnings: count("warning"), found, fixed, elf, memory })
}

/// The C code that CubeMX wrote for this project, without ST's drivers.
pub fn code(folder: &Path) -> String {
    let own = |p: &&PathBuf| p.extension().is_some_and(|e| e == "c") && !short(p, folder).split('/').any(|d| ["Drivers", "Middlewares", "build"].contains(&d));
    files(folder).iter().filter(own).map(|p| String::from_utf8_lossy(&fs::read(p).unwrap_or_default()).replace("\r\n", "\n")).collect()
}

/// What compiles without a warning and still hardly ever works: mostly defaults of CubeMX that nobody looked at. The
/// generated code is the place to look, since an .ioc does not hold what is left at its default.
pub fn doubts(code: &str, ioc: &Ioc) -> Vec<String> {
    let mut out = BTreeSet::new();
    for m in crate::re!(r"\bh(spi\d+)\.Init\.DataSize = SPI_DATASIZE_4BIT;").captures_iter(code) {
        let ip = m[1].to_uppercase();
        out.insert(format!("{ip} sends 4 bits at a time, the default of CubeMX on this chip. Almost every device needs 8: {ip}: Data Size=8 Bits"));
    }
    for m in crate::re!(r"\bh(\w+)\.Init\.WordLength = UART_WORDLENGTH_8B;").captures_iter(code) {
        if ["EVEN", "ODD"].iter().any(|p| code.contains(&format!("h{}.Init.Parity = UART_PARITY_{p};", &m[1]))) {
            let ip = code.split(&format!("h{}.Instance = ", &m[1])).nth(1).and_then(|c| c.split(';').next()).unwrap_or(&m[1]);
            out.insert(format!("{ip} sends 7 data bits, because the parity bit is one of the 8. For 8 data bits and parity: {ip}: Word Length=9 Bits"));
        }
    }
    for m in crate::re!(r"= (ADC|DAC)\w*_T(\d+)_TRGO;").captures_iter(code) {
        let tim = format!("TIM{}", &m[2]);
        let init = code.split(&format!("void MX_{tim}_Init(void)\n{{")).nth(1).and_then(|c| c.split("\n}").next());
        if init.is_none_or(|c| c.contains("MasterOutputTrigger = TIM_TRGO_RESET")) {
            out.insert(format!("The {} waits for {tim}, which never gives a trigger: {tim}: Clock Source=Internal Clock; Trigger Event Selection=Update Event", &m[1]));
        }
    }
    for m in crate::re!(r"\bh(adc\d*)\.Init\.(?:(ConversionDataManagement) = ADC_CONVERSIONDATA_DR|DMAContinuousRequests = DISABLE);").captures_iter(code) {
        let (low, ip) = (&m[1], m[1].to_uppercase());
        if m.get(2).is_some() && code.contains(&format!("_REQUEST_{ip};")) {
            out.insert(format!("{ip} has a DMA channel but does not use it: {ip}: Conversion Data Management Mode=DMA Circular Mode"));
        } else if m.get(2).is_none() && code.contains(&format!("hdma_{low}.Init.Mode = DMA_CIRCULAR;")) {
            out.insert(format!("{ip} stops after one round of its circular DMA: {ip}: DMA Continuous Requests=Enabled"));
        }
    }
    let irqs: Vec<&str> = crate::re!(r"HAL_NVIC_EnableIRQ\((\w+)_IRQn\);").captures_iter(code).filter_map(|m| m.get(1)).map(|m| m.as_str()).collect();
    for m in crate::re!(r"(?i)(?:_REQUEST_|\bhdma_)((?:lp)?us?art\d+|i2c\d+)_[tr]x\b").captures_iter(code) {
        let ip = m[1].to_uppercase();
        let number = ip.trim_start_matches(|c: char| !c.is_ascii_digit());
        // USART3_4_LPUART1 is for USART4 too
        if !irqs.iter().any(|i| i.split('_').any(|part| part == ip || part == number && i.starts_with("USART") && ip.starts_with('U'))) {
            out.insert(format!("{ip} has DMA but no interrupt of its own, which the HAL needs to end a transfer: irq {ip}{}", if ip.starts_with("I2C") { " event" } else { "" }));
        }
    }
    for (key, _) in ioc.0.iter().filter(|(k, v)| !code.is_empty() && k.ends_with(".Signal") && v.starts_with("GPXTI")) {
        let pin = key.trim_end_matches(".Signal");
        let line = ioc.text(key).trim_start_matches("GPXTI").parse::<u32>().unwrap_or(99);
        let on = irqs.iter().filter_map(|i| crate::re!(r"^EXTI(\d+)(?:_(\d+))?").captures(i)).any(|m| {
            let n = |i| m.get(i).and_then(|x| x.as_str().parse::<u32>().ok());
            let (a, b) = (n(1).unwrap_or(99), n(2).or(n(1)).unwrap_or(99));
            (a.min(b)..=a.max(b)).contains(&line)
        });
        if !on && line < 99 && !ioc.text(&format!("{pin}.GPIO_ModeDefaultEXTI")).contains("_EVT_") {
            out.insert(format!("{pin} is set up as an interrupt that is not switched on: irq EXTI{line}"));
        }
    }
    out.into_iter().collect()
}

/// Newest change below a project folder, without the .ioc and what a build makes.
pub fn newest(folder: &Path) -> Option<SystemTime> {
    let mine = |p: &PathBuf| p.extension().is_some_and(|e| ["c", "h", "s", "ld", "txt", "json", "cmake", "ewp", "uvprojx", "cproject", "project"].iter().any(|x| e.eq_ignore_ascii_case(x))) && !short(p, folder).starts_with("build/") && !p.ends_with(".stm32cubemx_decisions.json");
    files(folder).iter().filter(|p| mine(p)).filter_map(|p| fs::metadata(p).and_then(|m| m.modified()).ok()).max()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "[3/40] Building C object CMakeFiles/x.dir/Core/Src/main.c.obj
C:/p/x/Core/Src/main.c: In function 'main':
C:/p/x/Core/Src/main.c:91:7: warning: unused variable 'a' [-Wunused-variable]
C:/p/x/Core/Src/main.c:91:7: warning: unused variable 'a' [-Wunused-variable]
C:/p/x/Core/Src/main.c:12:10: fatal error: nope.h: No such file or directory
c:/gcc/bin/ld.exe: warning: x.elf has a LOAD segment with RWX permissions
c:/gcc/bin/ld.exe: x.elf section `.text' will not fit in region `FLASH'
main.c:(.text+0x4): undefined reference to `foo'
/tmp/closer.c:(.text+0xc): warning: _close is not implemented and will always fail
CMake Warning at CMakeLists.txt:3 (message):
   text  data -Wall -Werror=return-type
[40/40] Linking C executable x.elf
";

    fn dir(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("stm32mx-{name}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// `STM32MX_LOOK=<folder> cargo test real_projects -- --ignored --nocapture`
    #[test]
    #[ignore = "looks at real projects"]
    fn doubts_about_real_projects() {
        for ioc in files(Path::new(&env::var("STM32MX_LOOK").unwrap())).iter().filter(|p| p.extension().is_some_and(|e| e == "ioc")) {
            println!("{}: {:#?}", ioc.display(), doubts(&code(ioc.parent().unwrap()), &Ioc::read(ioc).unwrap()));
        }
    }

    #[test]
    fn what_compiles_but_will_not_work_is_named() {
        let bad = "  hspi2.Init.DataSize = SPI_DATASIZE_4BIT;
  hadc1.Init.ExternalTrigConv = ADC_EXTERNALTRIG_T2_TRGO;
  hadc1.Init.ConversionDataManagement = ADC_CONVERSIONDATA_DR;
  hadc3.Init.DMAContinuousRequests = DISABLE;
  huart2.Instance = USART2;
  huart2.Init.WordLength = UART_WORDLENGTH_8B;
  huart2.Init.Parity = UART_PARITY_EVEN;
  hlpuart1.Init.WordLength = UART_WORDLENGTH_8B;
  hlpuart1.Init.Parity = UART_PARITY_NONE;
    hdma_adc3.Init.Mode = DMA_CIRCULAR;
    NodeConfig.Init.Request = GPDMA1_REQUEST_ADC1;
    handle.Init.Request = GPDMA1_REQUEST_USART3_RX;
    hdma_i2c1_tx.Instance = DMA1_Stream6;
    HAL_NVIC_EnableIRQ(EXTI9_5_IRQn);
static void MX_TIM2_Init(void);
static void MX_TIM2_Init(void)\n{
  sMasterConfig.MasterOutputTrigger = TIM_TRGO_RESET;\n}\n";
        let pins = Ioc::parse("PC13.Signal=GPXTI13\nPB7.Signal=GPXTI7\nPB1.Signal=GPXTI1\nPB1.GPIO_ModeDefaultEXTI=GPIO_MODE_EVT_RISING\nPA5.Signal=GPIO_Output");
        let found = doubts(bad, &pins);
        let starts = ["ADC1 has a DMA", "ADC3 stops", "I2C1 has DMA", "PC13 is", "SPI2 sends", "The ADC waits for TIM2", "USART2 sends 7", "USART3 has DMA"];
        assert!(found.len() == starts.len() && found.iter().zip(starts).all(|(f, s)| f.starts_with(s)), "{found:#?}");
        let good = bad
            .replace("4BIT", "8BIT")
            .replace("WORDLENGTH_8B", "WORDLENGTH_9B")
            .replace("TRGO_RESET", "TRGO_UPDATE")
            .replace("DATA_DR", "DATA_DMA_CIRCULAR")
            .replace("DISABLE", "ENABLE")
            .replace("EXTI9_5_IRQn);", "EXTI4_15_IRQn);\n HAL_NVIC_EnableIRQ(USART3_4_LPUART1_IRQn);\n HAL_NVIC_EnableIRQ(I2C1_EV_IRQn);");
        assert_eq!(doubts(&good, &pins), Vec::<String>::new());
    }

    #[test]
    fn every_kind_of_complaint_is_found_once() {
        let got = findings(OUTPUT, "C:/p/x");
        let at: Vec<(&str, &str)> = got.iter().filter(|f| !f.at.is_empty()).map(|f| (f.kind, f.at.as_str())).collect();
        assert_eq!(at, [("error", "Core/Src/main.c:12"), ("warning", "Core/Src/main.c:91")]);
        let said: String = got.iter().map(|f| format!("{} {} | ", f.kind, f.what)).collect();
        for part in ["error nope.h", "will not fit", "undefined reference", "RWX", "warning _close is not implemented", "CMake Warning"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert_eq!(got.len(), 7);
        let shouted = findings("C:/p/x/startup.s: Assembler messages:\nC:/p/x/startup.s:10: Warning: section attributes ignored\nC:/p/x/startup.s:12: Error: bad instruction\n", "C:/p/x");
        assert_eq!(shouted.iter().map(|f| (f.kind, f.at.as_str())).collect::<Vec<_>>(), [("error", "startup.s:12"), ("warning", "startup.s:10")]);
        assert!(findings("[1/2] Building C object a.c.obj\n[2/2] Linking C executable a.elf\n", "").is_empty());
    }

    #[test]
    fn the_linker_says_what_is_wrong() {
        let got = findings("c:/gcc/bin/ld.exe:C:/p/x/F.ld:91: non constant or forward reference address expression for section .ARM.extab\ncollect2.exe: error: ld returned 1 exit status\n", "");
        assert!(got.len() == 1 && got[0].what.contains("F.ld:91: non constant"));
    }

    #[test]
    fn a_linker_script_is_made_to_fit_an_old_gcc_only() {
        let d = dir("ld");
        fs::create_dir_all(d.join("Secure")).unwrap();
        let ld = d.join("Secure/F.ld");
        let text = "  .ARM.extab (READONLY) : /* The READONLY keyword is only supported in GCC11 and later */\r\n  .bss (NOLOAD) :\r\n  .mine (READONLY) :\r\n";
        fs::write(&ld, text).unwrap();
        assert!(fit_linker_scripts(&d, "13.3.1").is_empty() && fs::read_to_string(&ld).unwrap() == text);
        assert_eq!(fit_linker_scripts(&d, "10.3.1").len(), 1);
        assert_eq!(fs::read_to_string(&ld).unwrap(), text.replacen(" (READONLY)", " ", 1));
        assert!(fit_linker_scripts(&d, "10.3.1").is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn no_result_is_never_a_good_result() {
        let d = dir("none");
        if tools().iter().any(|(_, p)| p.is_none()) {
            assert!(project(&d, 60.0).unwrap_err().contains("not found on this computer"));
            return;
        }
        assert!(project(&d, 60.0).unwrap_err().contains("no CMakeLists.txt"));
        fs::write(d.join("CMakeLists.txt"), "cmake_minimum_required(VERSION 3.20)\nproject(x NONE)\n").unwrap();
        let got = project(&d, 60.0).unwrap();
        assert!(!got.ok && got.elf.is_empty() && got.found[0].what.contains("without an .elf"));
        fs::write(d.join("CMakeLists.txt"), "cmake_minimum_required(VERSION 3.20)\nproject(x NONE)\nmessage(FATAL_ERROR \"stop\")\n").unwrap();
        assert!(project(&d, 60.0).unwrap().errors >= 1);
        fs::remove_dir_all(d).unwrap();
    }
}
