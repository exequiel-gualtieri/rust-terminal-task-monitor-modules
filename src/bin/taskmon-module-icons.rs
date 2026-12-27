//! Icons for the panel. It carries Cascadia Mono NF, Microsoft's terminal font with icons.
//!
//! A font belongs to the terminal, not to the program inside it, so there are two ways:
//! - Classic console: the font is loaded while the module is on, only for the window of the panel. Nothing is installed.
//! - Windows Terminal only accepts installed fonts. The font is installed for this user, with a profile for taskmon.exe:
//!   Windows Terminal chooses it by itself when it opens that program, and the other tabs keep their font.
//!   Turning the module off removes both.
#[cfg(windows)]
fn main() -> std::process::ExitCode { icons::main() }
#[cfg(not(windows))]
fn main() {}

#[cfg_attr(not(windows), allow(dead_code))]
mod table {
    /// Part of the panel, or programs, and its symbol. All are in the font.
    pub const PARTS: [(&str, char); 7] = [("cpu", '\u{f4bc}'), ("gpu", '\u{f108}'), ("ram", '\u{e266}'), ("process", '\u{f013}'),
        ("module:disk", '\u{f0a0}'), ("module:network", '\u{f1eb}'), ("module:icons", '\u{f005}')];
    pub const PROGRAMS: [(char, &str); 39] = [
        ('\u{f268}', "chrome"), ('\u{f269}', "firefox"), ('\u{f282}', "msedge msedgewebview2"), ('\u{f26a}', "opera"), ('\u{f0ac}', "brave vivaldi"),
        ('\u{f07b}', "explorer"), ('\u{f120}', "cmd conhost openconsole windowsterminal wezterm-gui alacritty wsl wslhost"), ('\u{e683}', "powershell pwsh"),
        ('\u{e70c}', "code devenv"), ('\u{f1bc}', "spotify"), ('\u{f1b6}', "steam steamwebhelper"), ('\u{f198}', "slack"), ('\u{f1d3}', "git git-remote-https"),
        ('\u{e73c}', "python pythonw"), ('\u{e718}', "node"), ('\u{e7a8}', "cargo rustc rust-analyzer"), ('\u{e738}', "java javaw"),
        ('\u{f085}', "svchost services runtimebroker dllhost taskhostw"), ('\u{f17a}', "system registry smss csrss wininit winlogon lsass"), ('\u{f028}', "audiodg"),
        ('\u{f132}', "msmpeng mpdefendercoreservice nissrv securityhealthservice securityhealthsystray"), ('\u{f002}', "searchhost searchindexer searchapp everything"),
        ('\u{f2d0}', "dwm sihost shellexperiencehost startmenuexperiencehost applicationframehost"), ('\u{f2c6}', "telegram"), ('\u{f232}', "whatsapp"),
        ('\u{f0c0}', "ms-teams teams discord"), ('\u{f03d}', "obs64 zoom"), ('\u{f04b}', "vlc mpv"), ('\u{f15c}', "notepad notepad++"),
        ('\u{f080}', "taskmgr perfmon"), ('\u{f21e}', "taskmon"), ('\u{f1c2}', "winword"), ('\u{f1c3}', "excel"), ('\u{f1c4}', "powerpnt"),
        ('\u{f1c1}', "acrobat acrord32"), ('\u{f0e0}', "outlook olk thunderbird"), ('\u{f0c2}', "onedrive dropbox googledrivefs"), ('\u{f1c0}', "postgres mysqld sqlservr"), ('\u{f02f}', "spoolsv")];
}

#[cfg(windows)]
mod icons {
    use super::table::{PARTS, PROGRAMS};
    use rust_terminal_task_monitor_modules::{wait_for_goodbye, Call};
    use std::ffi::{c_void, OsString};
    use std::io::Write;
    use std::os::windows::{ffi::{OsStrExt, OsStringExt}, fs::MetadataExt};
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant, SystemTime};
    type Handle = *mut c_void;

    const FONT: &[u8] = include_bytes!("../../fonts/CascadiaMonoNF-Regular.ttf");
    const LICENSE: &str = include_str!("../../fonts/LICENSE-Cascadia.txt");
    const FACE: &str = "Cascadia Mono NF";
    const FILE: &str = "CascadiaMonoNF-Regular-taskmon.ttf";
    const VALUE: &str = "Cascadia Mono NF (taskmon) (TrueType)";
    const KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
    /// Name of the profile, and title of its tabs.
    const TITLE: &str = "Task Monitor";
    const SETTINGS: [&str; 3] = [r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json",
        r"Packages\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\LocalState\settings.json", r"Microsoft\Windows Terminal\settings.json"];
    const HKCU: Handle = 0x8000_0001u32 as i32 as isize as Handle;

    #[repr(C)] #[derive(Clone, Copy, Default)] struct Coord { x: i16, y: i16 }
    #[repr(C)] #[derive(Clone, Copy)] struct FontInfo { size: u32, index: u32, cell: Coord, family: u32, weight: u32, face: [u16; 32] }
    #[repr(C)] struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }
    const LOCAL_APP_DATA: Guid = Guid { a: 0xF1B32785, b: 0x6FBA, c: 0x4FCF, d: [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91] };

    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
        fn AttachConsole(pid: u32) -> i32;
        fn SetConsoleCtrlHandler(handler: *const c_void, add: i32) -> i32;
        fn GetConsoleWindow() -> Handle;
        fn GetConsoleTitleW(text: *mut u16, len: u32) -> u32;
        fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, how: u32, flags: u32, template: Handle) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
        fn GetCurrentConsoleFontEx(h: Handle, maximized: i32, info: *mut FontInfo) -> i32;
        fn SetCurrentConsoleFontEx(h: Handle, maximized: i32, info: *const FontInfo) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(h: Handle, flags: u32, text: *mut u16, len: *mut u32) -> i32;
        fn GetProcessTimes(h: Handle, start: *mut u64, end: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegCreateKeyExW(key: Handle, name: *const u16, reserved: u32, class: *const u16, options: u32, access: u32, security: *const c_void, out: *mut Handle, how: *mut u32) -> i32;
        fn RegSetValueExW(key: Handle, name: *const u16, reserved: u32, kind: u32, data: *const u8, len: u32) -> i32;
        fn RegDeleteValueW(key: Handle, name: *const u16) -> i32;
        fn RegCloseKey(key: Handle) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetClassNameW(window: Handle, name: *mut u16, len: i32) -> i32;
        fn SendNotifyMessageW(window: Handle, message: u32, w: usize, l: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn AddFontResourceExW(file: *const u16, flags: u32, reserved: *const c_void) -> i32;
        fn RemoveFontResourceExW(file: *const u16, flags: u32, reserved: *const c_void) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" { fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: Handle, path: *mut *mut u16) -> i32; }
    #[link(name = "ole32")]
    extern "system" { fn CoTaskMemFree(memory: *const c_void); }

    fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> { s.as_ref().encode_wide().chain([0]).collect() }
    fn text(buffer: &[u16]) -> String { String::from_utf16_lossy(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())]) }

    fn local_app_data() -> Option<PathBuf> {
        let mut path = null_mut();
        // SAFETY: valid identifier and output. Windows returns a null-terminated text, freed once after copying it.
        unsafe {
            let found = SHGetKnownFolderPath(&LOCAL_APP_DATA, 0, null_mut(), &mut path) >= 0 && !path.is_null();
            let base = found.then(|| { let n = (0..).take_while(|i| *path.add(*i) != 0).count(); PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, n))) });
            CoTaskMemFree(path.cast());
            base.filter(|p| p.is_dir())
        }
    }
    /// The font in the Windows session, without installing it. Dropping it leaves nothing behind.
    struct Loaded(PathBuf);
    impl Loaded {
        fn new() -> Option<Self> {
            let folder = local_app_data()?.join(r"Temp\taskmon-icons");
            std::fs::create_dir_all(&folder).ok()?;
            // Files of panels that were closed badly. Those in use cannot be deleted, and stay.
            for old in std::fs::read_dir(&folder).ok()?.flatten() { let _ = std::fs::remove_file(old.path()); }
            let file = folder.join(format!("{}.ttf", std::process::id()));
            std::fs::write(&file, FONT).ok()?;
            let loaded = Self(file);
            // SAFETY: null-terminated path of the file just written; without flags, the console can also see it.
            (unsafe { AddFontResourceExW(wide(&loaded.0).as_ptr(), 0, null()) } > 0).then_some(loaded)
        }
    }
    impl Drop for Loaded {
        fn drop(&mut self) {
            // SAFETY: the same path and flags given when loading it.
            unsafe { RemoveFontResourceExW(wide(&self.0).as_ptr(), 0, null()); }
            for _ in 0..20 {
                if std::fs::remove_file(&self.0).is_ok() { break; }
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(folder) = self.0.parent() { let _ = std::fs::remove_dir(folder); } // only if empty
        }
    }

    /// Joins the console of the panel for a moment. Leaving it does not affect the panel.
    struct Console(Handle);
    impl Console {
        fn join(host: u32) -> Option<Self> {
            // SAFETY: plain calls; the handle opened here is closed when dropping it. Ignoring Ctrl+C keeps this
            // process out of the keys of the panel.
            unsafe {
                FreeConsole();
                if AttachConsole(host) == 0 { return None; }
                SetConsoleCtrlHandler(null(), 1);
                Some(Self(CreateFileW(wide("CONOUT$").as_ptr(), 0xC000_0000, 3, null(), 3, 0, null_mut())))
            }
        }
        /// Windows Terminal and others give a different kind of window.
        fn classic(&self) -> bool {
            let mut class = [0u16; 64];
            // SAFETY: buffer with its stated size; the window may be null and then the text stays empty.
            unsafe { GetClassNameW(GetConsoleWindow(), class.as_mut_ptr(), 64); }
            text(&class) == "ConsoleWindowClass"
        }
        fn title(&self) -> String {
            let mut title = [0u16; 256];
            // SAFETY: buffer with its stated size.
            unsafe { GetConsoleTitleW(title.as_mut_ptr(), 256); }
            text(&title)
        }
        fn font(&self) -> Option<FontInfo> {
            // SAFETY: a plain structure valid when zeroed, with its size in the first field as Windows asks.
            unsafe {
                let mut font: FontInfo = std::mem::zeroed();
                font.size = std::mem::size_of::<FontInfo>() as u32;
                (GetCurrentConsoleFontEx(self.0, 0, &mut font) != 0).then_some(font)
            }
        }
        fn set_font(&self, font: &FontInfo) -> bool {
            // SAFETY: complete structure, either read from Windows or built from one.
            unsafe { SetCurrentConsoleFontEx(self.0, 0, font); }
            self.font().is_some_and(|now| now.face == font.face)
        }
    }
    // SAFETY: closes the handle opened above and leaves the console joined there.
    impl Drop for Console { fn drop(&mut self) { unsafe { CloseHandle(self.0); FreeConsole(); } } }

    /// The font of this window while the module is on. Returns the one it had.
    fn use_font(host: u32) -> Option<FontInfo> {
        let console = Console::join(host)?;
        let before = console.font()?;
        let name = wide(FACE);
        let mut font = FontInfo { index: 0, family: 0x36, weight: 400, face: [0; 32], ..before };
        font.cell.x = 0; // the width that goes with the same height
        font.face[..name.len()].copy_from_slice(&name);
        if console.set_font(&font) { return Some(before); }
        console.set_font(&before);
        None
    }
    /// Program of the panel, and when it started.
    fn program(pid: u32) -> Option<(PathBuf, u64)> {
        let (mut path, mut len, mut times) = ([0u16; 1024], 1024u32, [0u64; 4]);
        // SAFETY: query-only access; valid outputs and the length of the buffer. The handle is closed once.
        unsafe {
            let process = OpenProcess(0x1000, 0, pid);
            if process.is_null() { return None; }
            let [start, end, kernel, user] = &mut times;
            let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0 && GetProcessTimes(process, start, end, kernel, user) != 0;
            CloseHandle(process);
            found.then(|| (PathBuf::from(OsString::from_wide(&path[..len as usize])), times[0]))
        }
    }

    /// What Windows Terminal needs: the font installed for this user and a profile for taskmon.exe.
    struct Setup { base: PathBuf, font: PathBuf, profile: PathBuf }
    impl Setup {
        fn new() -> Option<Self> {
            let base = local_app_data()?;
            Some(Self { font: base.join(r"Microsoft\Windows\Fonts").join(FILE), profile: base.join(r"Microsoft\Windows Terminal\Fragments\taskmon\taskmon.json"), base })
        }
        /// The one from the Store is a special link that cannot be opened as a file, only looked at.
        fn has_terminal(&self) -> bool { [r"Microsoft\WindowsApps\wt.exe", SETTINGS[2]].iter().any(|p| std::fs::symlink_metadata(self.base.join(p)).is_ok()) }
        fn text(exe: &Path) -> Option<String> {
            let exe = super::json(exe.to_str()?);
            Some(format!("{{\"profiles\":[{{\"name\":\"{TITLE}\",\"commandline\":\"\\\"{exe}\\\"\",\"icon\":\"{exe}\",\"tabTitle\":\"{TITLE}\",\"font\":{{\"face\":\"{FACE}\"}}}}]}}\n"))
        }
        /// When the profile was written, if everything is in place for this program.
        fn since(&self, exe: &Path) -> Option<u64> {
            if !self.font.is_file() || std::fs::read_to_string(&self.profile).ok()? != Self::text(exe)? { return None; }
            Some(std::fs::metadata(&self.profile).ok()?.last_write_time())
        }
        fn settings(&self) -> impl Iterator<Item = PathBuf> + '_ { SETTINGS.iter().map(|p| self.base.join(p)).filter(|p| p.is_file()) }
        /// Windows Terminal looks at its profiles again when the date of its settings changes. Their text is not touched.
        fn refresh(&self) {
            for file in self.settings() { let _ = std::fs::File::options().append(true).open(file).and_then(|f| f.set_modified(SystemTime::now())); }
        }
        fn install(&self, exe: &Path) -> Option<()> {
            if self.since(exe).is_some() { return Some(()); }
            for file in [&self.font, &self.profile] { std::fs::create_dir_all(file.parent()?).ok()?; }
            if std::fs::read(&self.font).ok().as_deref() != Some(FONT) { std::fs::write(&self.font, FONT).ok()?; }
            std::fs::write(self.font.with_extension("LICENSE.txt"), LICENSE).ok()?;
            if !register(Some(&self.font)) { return None; }
            // SAFETY: null-terminated path of the file just written.
            unsafe { AddFontResourceExW(wide(&self.font).as_ptr(), 0, null()); }
            announce();
            std::fs::write(&self.profile, Self::text(exe)?).ok()?;
            self.refresh();
            // Windows takes a moment to offer the font, and Windows Terminal to read the profile and write its name.
            let start = Instant::now();
            let known = || self.settings().any(|f| std::fs::read_to_string(f).is_ok_and(|s| s.contains(TITLE)));
            while start.elapsed() < Duration::from_millis(2500) || !known() && start.elapsed() < Duration::from_secs(6) { std::thread::sleep(Duration::from_millis(100)); }
            Some(())
        }
        fn left(&self) -> bool { self.font.exists() || self.profile.exists() }
        /// False: an open window is still using the font. It is no longer installed, and its file goes the next time.
        fn remove(&self) -> bool {
            if std::fs::remove_file(&self.profile).is_ok() { let _ = std::fs::remove_dir(self.profile.parent().unwrap_or(&self.profile)); self.refresh(); }
            register(None);
            // SAFETY: the same path and flags given when installing. Each call undoes one, and there may have been several.
            unsafe { for _ in 0..8 { if RemoveFontResourceExW(wide(&self.font).as_ptr(), 0, null()) == 0 { break; } } }
            announce();
            let _ = std::fs::remove_file(self.font.with_extension("LICENSE.txt"));
            for _ in 0..20 {
                if std::fs::remove_file(&self.font).is_ok() || !self.font.exists() { return true; }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        }
    }
    /// Entry in the user's own font list. None removes it.
    fn register(path: Option<&Path>) -> bool {
        let mut key = null_mut();
        // SAFETY: null-terminated names and a buffer with its exact size in bytes; the key is closed once.
        unsafe {
            if RegCreateKeyExW(HKCU, wide(KEY).as_ptr(), 0, null(), 0, 0x2, null(), &mut key, null_mut()) != 0 { return false; }
            let done = match path {
                Some(path) => { let data = wide(path); RegSetValueExW(key, wide(VALUE).as_ptr(), 0, 1, data.as_ptr().cast(), data.len() as u32 * 2) == 0 }
                None => matches!(RegDeleteValueW(key, wide(VALUE).as_ptr()), 0 | 2),
            };
            RegCloseKey(key);
            done
        }
    }
    fn announce() {
        // SAFETY: HWND_BROADCAST and WM_FONTCHANGE, without data. It does not wait for the other windows.
        unsafe { SendNotifyMessageW(0xffff as Handle, 0x1d, 0, 0); }
    }
    fn icons() -> String {
        let mut lines = String::new();
        for (key, icon) in PARTS { lines.push_str(&format!("icon {key} {icon}\n")); }
        for (icon, names) in PROGRAMS {
            for name in names.split(' ') { lines.push_str(&format!("icon exe:{name}{} {icon}\n", if matches!(name, "system" | "registry") { "" } else { ".exe" })); }
        }
        lines
    }

    pub fn main() -> ExitCode {
        let call = Call::read();
        let host = call.host.unwrap_or(0);
        // The output is taken before changing consoles, which may replace it.
        let Ok(mut out) = std::os::windows::io::AsHandle::as_handle(&std::io::stdout()).try_clone_to_owned().map(std::fs::File::from) else { return ExitCode::FAILURE };
        let mut say = |s: &str| { let _ = out.write_all(s.as_bytes()); };
        say("TASKMON/2 icons\n");
        let (Some(setup), Some((exe, started))) = (Setup::new(), program(host)) else { say("name Icons|Iconos\nkeep\n"); return ExitCode::SUCCESS };
        let failed = format!("note {}\n", call.tr("It did not work", "No ha funcionado"));
        if std::env::args().nth(1).as_deref() == Some("off") {
            if setup.left() && !setup.remove() { say(&format!("note {}\n", call.tr("Off. One file goes when you close it", "Quitado. Un archivo se borrará después"))); }
            return ExitCode::SUCCESS;
        }
        match call.action.as_deref() {
            Some("window") => {
                say(if !setup.has_terminal() || setup.install(&exe).is_some() { "reopen\n" } else { &failed });
                return ExitCode::SUCCESS;
            }
            Some(_) => return ExitCode::from(2),
            None => {}
        }
        say("name Icons|Iconos\nabout Icons for the panel and its programs|Iconos para el panel y los programas\n");
        // Left by a removal while the font was in use.
        if setup.font.exists() && !setup.profile.exists() { let _ = std::fs::remove_file(&setup.font); }
        let (classic, title) = Console::join(host).map_or((false, String::new()), |c| (c.classic(), c.title()));
        if !classic {
            // Windows Terminal used the profile if it was there before the panel started, and the panel was opened from
            // Windows or from the profile itself. Typed in another tab, it has the font of that tab.
            let var = |name| std::env::var_os(name).is_some();
            let ready = setup.since(&exe).is_some_and(|since| since < started) && (title.starts_with(TITLE) || !var("WT_SESSION") && !var("TERM_PROGRAM"));
            if ready { say(&format!("{}undo\nkeep\n", icons())); }
            else {
                say(&format!("note {}\n", call.tr("Preparing the font...", "Preparando la fuente...")));
                if setup.has_terminal() && setup.install(&exe).is_none() { say(&format!("undo\n{failed}keep\n")); return ExitCode::SUCCESS; }
                say(&format!("undo\nnote {}\naction window {}\nreopen\nkeep\n", call.tr("They are seen in a new window", "Se ven en una ventana nueva"),
                    call.tr("Open a window with icons", "Abrir una ventana con iconos")));
            }
            wait_for_goodbye();
            return ExitCode::SUCCESS;
        }
        if setup.left() { say("undo\n"); }
        let Some(font) = Loaded::new() else { say(&format!("note {}\nkeep\n", call.tr("Could not load the font", "No se pudo cargar la fuente"))); return ExitCode::SUCCESS };
        let Some(before) = use_font(host) else { say(&format!("note {}\nkeep\n", call.tr("The console did not accept the font", "La consola no ha aceptado la fuente"))); return ExitCode::SUCCESS };
        say(&(icons() + "keep\n"));
        wait_for_goodbye();
        // The window goes back to its font before this one disappears.
        if let Some(console) = Console::join(host) { console.set_font(&before); }
        drop(font);
        ExitCode::SUCCESS
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn json(s: &str) -> String { s.chars().flat_map(|c| match c { '"' | '\\' => vec!['\\', c], c if c < ' ' => vec![' '], c => vec![c] }).collect() }

#[cfg(test)]
mod tests {
    use super::table::*;
    #[test] fn paths_are_valid_in_json() { assert_eq!(super::json(r#"C:\a "b"\x"#), r#"C:\\a \"b\"\\x"#); }
    #[test] fn every_program_has_one_icon() {
        let mut names: Vec<_> = PROGRAMS.iter().flat_map(|p| p.1.split(' ')).collect();
        let total = names.len();
        names.sort_unstable(); names.dedup();
        assert_eq!(names.len(), total);
        assert!(PROGRAMS.iter().map(|p| p.0).chain(PARTS.iter().map(|p| p.1)).all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)));
    }
}
