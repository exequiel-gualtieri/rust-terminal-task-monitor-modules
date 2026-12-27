//! Icons for the panel. It carries Cascadia Mono NF, Microsoft's terminal font with icons, and
//! installs nothing: the font is loaded while the module is on, and only the window of the panel uses it.
//!
//! A font belongs to the terminal, not to the program inside it. The classic console gives each window
//! its own; Windows Terminal only accepts installed fonts, so there the module offers to open the panel
//! in a classic window.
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
    use std::os::windows::{ffi::{OsStrExt, OsStringExt}, process::CommandExt};
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitCode, Stdio};
    use std::ptr::{null, null_mut};
    use std::time::Duration;
    type Handle = *mut c_void;

    const FONT: &[u8] = include_bytes!("../../fonts/CascadiaMonoNF-Regular.ttf");
    const FACE: &str = "Cascadia Mono NF";

    #[repr(C)] #[derive(Clone, Copy, Default)] struct Coord { x: i16, y: i16 }
    #[repr(C)] #[derive(Clone, Copy)] struct FontInfo { size: u32, index: u32, cell: Coord, family: u32, weight: u32, face: [u16; 32] }
    #[repr(C)] struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }
    #[repr(C)] struct Text { bytes: u16, room: u16, start: *const u16 }
    const LOCAL_APP_DATA: Guid = Guid { a: 0xF1B32785, b: 0x6FBA, c: 0x4FCF, d: [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91] };

    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
        fn AttachConsole(pid: u32) -> i32;
        fn SetConsoleCtrlHandler(handler: *const c_void, add: i32) -> i32;
        fn GetConsoleWindow() -> Handle;
        fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, how: u32, flags: u32, template: Handle) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
        fn GetCurrentConsoleFontEx(h: Handle, maximized: i32, info: *mut FontInfo) -> i32;
        fn SetCurrentConsoleFontEx(h: Handle, maximized: i32, info: *const FontInfo) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    }
    #[link(name = "ntdll")]
    extern "system" { fn NtQueryInformationProcess(process: Handle, class: u32, out: *mut c_void, len: u32, needed: *mut u32) -> i32; }
    #[link(name = "user32")]
    extern "system" { fn GetClassNameW(window: Handle, name: *mut u16, len: i32) -> i32; }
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

    fn folder() -> Option<PathBuf> {
        let mut path = null_mut();
        // SAFETY: valid identifier and output. Windows returns a null-terminated text, freed once after copying it.
        let base = unsafe {
            let found = SHGetKnownFolderPath(&LOCAL_APP_DATA, 0, null_mut(), &mut path) >= 0 && !path.is_null();
            let base = found.then(|| { let n = (0..).take_while(|i| *path.add(*i) != 0).count(); PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, n))) });
            CoTaskMemFree(path.cast());
            base?
        };
        Some(base.join(r"Temp\taskmon-icons"))
    }
    /// The font in the Windows session, without installing it. Dropping it leaves nothing behind.
    struct Loaded(PathBuf);
    impl Loaded {
        fn new() -> Option<Self> {
            let folder = folder()?;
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
    fn command_line(pid: u32) -> Option<OsString> {
        let mut data = vec![0usize; 8192];
        // SAFETY: query-only access and a buffer with its size in bytes. Windows writes the header at its start and
        // the text after it, inside the same buffer. The handle is closed once.
        unsafe {
            let process = OpenProcess(0x1000, 0, pid);
            if process.is_null() { return None; }
            const COMMAND_LINE: u32 = 60;
            let status = NtQueryInformationProcess(process, COMMAND_LINE, data.as_mut_ptr().cast(), std::mem::size_of_val(&data[..]) as u32, null_mut());
            CloseHandle(process);
            let header = &*data.as_ptr().cast::<Text>();
            if status < 0 || header.start.is_null() { return None; }
            Some(OsString::from_wide(std::slice::from_raw_parts(header.start, usize::from(header.bytes) / 2)))
        }
    }
    /// The same panel, with the same options, in a classic console.
    fn open_window(host: u32) -> Option<()> {
        let console = Path::new(&std::env::var_os("SystemRoot")?).join(r"System32\conhost.exe");
        Command::new(console).raw_arg(command_line(host)?).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok().map(drop)
    }

    pub fn main() -> ExitCode {
        let call = Call::read();
        let host = call.host.unwrap_or(0);
        // The output is taken before changing consoles, which may replace it.
        let Ok(mut out) = std::os::windows::io::AsHandle::as_handle(&std::io::stdout()).try_clone_to_owned().map(std::fs::File::from) else { return ExitCode::FAILURE };
        let mut say = |s: &str| out.write_all(s.as_bytes()).is_ok();
        say("TASKMON/2 icons\n");
        match call.action.as_deref() {
            Some("window") => {
                let done = open_window(host).is_some();
                say(&format!("note {}\n", if done { call.tr("Opened: you can close this one", "Abierta: ya puedes cerrar esta") } else { call.tr("It did not work", "No ha funcionado") }));
                return ExitCode::SUCCESS;
            }
            Some(_) => return ExitCode::from(2),
            None => {}
        }
        say("name Icons|Iconos\nabout Icons in this window. Installs nothing|Iconos en esta ventana. No instala nada\n");
        if !Console::join(host).is_some_and(|c| c.classic()) {
            say(&format!("action window {}\nnote {}\nkeep\n", call.tr("Open in a window with icons", "Abrir en una ventana con iconos"),
                call.tr("Not possible in this terminal", "En esta terminal no se puede")));
            wait_for_goodbye();
            return ExitCode::SUCCESS;
        }
        let Some(font) = Loaded::new() else { say(&format!("note {}\nkeep\n", call.tr("Could not load the font", "No se pudo cargar la fuente"))); return ExitCode::SUCCESS };
        let Some(before) = use_font(host) else { say(&format!("note {}\nkeep\n", call.tr("The console did not accept the font", "La consola no ha aceptado la fuente"))); return ExitCode::SUCCESS };
        let mut icons = String::new();
        for (key, icon) in PARTS { icons.push_str(&format!("icon {key} {icon}\n")); }
        for (icon, names) in PROGRAMS {
            for name in names.split(' ') { icons.push_str(&format!("icon exe:{name}{} {icon}\n", if matches!(name, "system" | "registry") { "" } else { ".exe" })); }
        }
        say(&(icons + "keep\n"));
        wait_for_goodbye();
        // The window goes back to its font before this one disappears.
        if let Some(console) = Console::join(host) { console.set_font(&before); }
        drop(font);
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::table::*;
    #[test] fn every_program_has_one_icon() {
        let mut names: Vec<_> = PROGRAMS.iter().flat_map(|p| p.1.split(' ')).collect();
        let total = names.len();
        names.sort_unstable(); names.dedup();
        assert_eq!(names.len(), total);
        assert!(PROGRAMS.iter().map(|p| p.0).chain(PARTS.iter().map(|p| p.1)).all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)));
    }
}
