//! Where CubeMX is, where our own files are, and how the AI apps learn about this program.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

const SKILL: &str = include_str!("../skill/SKILL.md");

#[derive(Clone, Debug, Default)]
pub struct Mx {
    pub dir: PathBuf,
    pub exe: PathBuf,
}

pub fn home() -> PathBuf {
    env::home_dir().unwrap_or_default()
}

/// What this program keeps on this computer: the open job, what it learned, a log of the runs.
pub fn folder() -> PathBuf {
    if let Some(own) = env::var_os("STM32MX_DATA") {
        return own.into();
    }
    if cfg!(windows) {
        return env::var_os("LOCALAPPDATA").map_or_else(home, PathBuf::from).join("stm32mx");
    }
    if cfg!(target_os = "macos") {
        return home().join("Library/Application Support/stm32mx");
    }
    env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from).join("stm32mx")
}

impl Mx {
    /// CubeMX in this folder, if it is there. In an app of macOS the program that starts it is in another folder than
    /// its Java parts and the list of chips, which are what we need.
    fn at(dir: &Path) -> Option<Mx> {
        let there = |dir: PathBuf| ["STM32CubeMX.exe", "STM32CubeMX"].iter().map(|n| dir.join(n)).find(|p| p.is_file() && dir.join("db").is_dir()).map(|exe| Mx { dir, exe });
        ["", "Contents/Resources", "Contents/MacOs", "Contents/MacOS", "../Resources"].iter().find_map(|sub| there(if sub.is_empty() { dir.into() } else { dir.join(sub) }))
    }

    pub fn find() -> Result<Mx, String> {
        if let Some(own) = env::var_os("STM32MX_HOME") {
            let own = PathBuf::from(own);
            return Mx::at(&own).ok_or(format!("STM32MX_HOME is {}, but STM32CubeMX is not in it.", own.display()));
        }
        places().iter().find_map(|p| Mx::at(p)).ok_or_else(|| "STM32CubeMX was not found on this computer. If it is installed, set the environment variable STM32MX_HOME to its folder. If not, ask the user to install it from st.com.".into())
    }

    fn bin(&self) -> PathBuf {
        ["jre/bin", "jre/Contents/Home/bin"].iter().map(|b| self.dir.join(b)).find(|b| b.is_dir()).unwrap_or_default()
    }

    pub fn java(&self) -> PathBuf {
        self.bin().join(if cfg!(windows) { "java.exe" } else { "java" })
    }

    /// The Java that opens no console window.
    pub fn java_window(&self) -> PathBuf {
        self.bin().join(if cfg!(windows) { "javaw.exe" } else { "java" })
    }

    /// The options CubeMX starts Java with.
    pub fn flags(&self) -> Vec<String> {
        let own = fs::read_to_string(self.dir.join("STM32CubeMX.l4j.ini")).unwrap_or_default();
        let own: Vec<String> = own.lines().map(|l| l.trim().trim_start_matches('\u{feff}')).filter(|l| !l.is_empty() && !l.starts_with('#')).flat_map(split_flags).collect();
        if own.is_empty() { split_flags("--add-exports java.desktop/sun.awt=ALL-UNNAMED --add-opens java.desktop/java.awt=ALL-UNNAMED -Dfile.encoding=UTF8") } else { own }
    }
}

fn places() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for key in [r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"] {
            let mut ask = std::process::Command::new("reg");
            let said = crate::mx::quiet(ask.args(["query", key, "/s", "/f", "STM32CubeMX"])).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            for value in said.lines().filter_map(|l| l.split_once("REG_SZ")).map(|(_, v)| v.trim().trim_matches('"')) {
                out.extend(Path::new(value).ancestors().take(3).filter(|p| p.is_absolute()).map(PathBuf::from)); // the folder itself, or a file in it
            }
        }
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(env::var_os).map(PathBuf::from) {
            out.extend(["STMicroelectronics/STM32Cube/STM32CubeMX", "Programs/STM32CubeMX"].map(|p| base.join(p)));
        }
        out.push(r"C:\ST\STM32CubeMX".into());
    }
    if cfg!(target_os = "macos") {
        for base in [PathBuf::from("/Applications"), home().join("Applications")] {
            for app in ["STMicroelectronics/STM32CubeMX.app", "STM32CubeMX.app"] {
                out.push(base.join(app));
            }
        }
    }
    out.extend(["STM32CubeMX", "Documents/mx", "Documents/STM32CubeMX"].map(|p| home().join(p)));
    out.extend(["/usr/local/STMicroelectronics/STM32Cube/STM32CubeMX", "/opt/STM32CubeMX", "/opt/st/STM32CubeMX", "/opt/stm32cubemx"].map(PathBuf::from));
    out.extend(env::var_os("PATH").iter().flat_map(env::split_paths));
    out
}

fn split_flags(line: &str) -> Vec<String> {
    let (mut out, mut now, mut quoted) = (vec![], String::new(), false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => out.extend((!now.is_empty()).then(|| std::mem::take(&mut now))),
            c => now.push(c),
        }
    }
    out.extend((!now.is_empty()).then_some(now));
    out
}

/// Put the skill where the AI apps look for skills. Returns the files written.
pub fn install() -> Result<Vec<String>, String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let text = SKILL.replace("{{STM32MX}}", &me.to_string_lossy().replace('\\', "/"));
    let mut done = vec![];
    for app in [".claude", ".agents"] {
        let dir = home().join(app).join("skills").join("stm32cubemx");
        fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join("SKILL.md"), &text)).map_err(|e| format!("{}: {e}", dir.display()))?;
        done.push(dir.join("SKILL.md").display().to_string());
    }
    Ok(done)
}

/// The full path of a program, or None when it is not installed.
pub fn which(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.into() };
    env::split_paths(&env::var_os("PATH")?).map(|d| d.join(&file)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_an_app_of_macos_the_java_parts_are_found() {
        let app = env::temp_dir().join(format!("stm32mx-app-{}/STM32CubeMX.app", std::process::id()));
        for file in ["Contents/MacOs/STM32CubeMX", "Contents/Resources/STM32CubeMX", "Contents/Resources/db/mcu/families.xml"] {
            fs::create_dir_all(app.join(file).parent().unwrap()).unwrap();
            fs::write(app.join(file), "").unwrap();
        }
        for given in [app.clone(), app.join("Contents/MacOs")] {
            assert!(Mx::at(&given).unwrap().dir.ends_with("Resources"));
        }
        fs::remove_dir_all(app.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_head_of_the_skill_is_valid_yaml() {
        let head = SKILL.split("---").nth(1).unwrap();
        for line in head.trim().lines() {
            let (key, value) = line.split_once(": ").unwrap();
            assert!(["name", "description"].contains(&key.trim()));
            let quoted = value.len() > 2 && value.starts_with('"') && value.ends_with('"') && !value[1..value.len() - 1].contains(['"', '\\']);
            assert!(quoted || !value.contains([':', '#', '"', '\'']), "{line}");
        }
    }

    #[test]
    fn java_options_keep_their_backslashes_and_quotes() {
        assert_eq!(split_flags(r#"--add-exports java.desktop/sun.awt=ALL-UNNAMED -Dx="C:\a b\c""#), ["--add-exports", "java.desktop/sun.awt=ALL-UNNAMED", r"-Dx=C:\a b\c"]);
    }

    #[test]
    fn cubemx_is_found_on_every_system() {
        for (exe, bin, java) in [("STM32CubeMX.exe", "jre/bin", "windows and linux"), ("STM32CubeMX", "jre/Contents/Home/bin", "macos")] {
            let dir = env::temp_dir().join(format!("stm32mx-find-{}-{}", std::process::id(), java.replace(' ', "-")));
            fs::create_dir_all(dir.join(bin)).unwrap();
            fs::write(dir.join(exe), "").unwrap();
            assert!(Mx::at(&dir).is_none()); // only the starter
            fs::create_dir_all(dir.join("db")).unwrap();
            let mx = Mx::at(&dir).unwrap();
            assert_eq!(mx.exe, dir.join(exe));
            assert!(mx.java().starts_with(dir.join(bin)) && mx.flags().iter().any(|f| f.starts_with("java.desktop/java.awt")));
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
