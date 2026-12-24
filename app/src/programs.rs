//! What the program in the foreground is, and the file ukgame.txt.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};
use ukcore::games::{self, AppInfo, Rules};
use ukcore::hook::{App, MAX_CHAT_KEYS};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

const TEMPLATE: &str = "\u{FEFF}\
# DANH SÁCH GAME VÀ CHƯƠNG TRÌNH CỦA UNIKEY\r\n\
#\r\n\
# UniKey tự nhận ra phần lớn game. Chỉ cần thêm dòng ở đây khi nó nhận sai,\r\n\
# hoặc khi game dùng phím khác để mở khung chat.\r\n\
#\r\n\
#   tengame.exe = enter        là game, phím Enter mở khung chat\r\n\
#   tengame.exe = y u /        là game, phím Y, U hoặc / mở khung chat\r\n\
#   tengame.exe = enter cham   như trên, nhưng sửa chữ chậm lại: dùng khi chat bị double chữ\r\n\
#   !tenchuongtrinh.exe        không phải game, luôn gõ dấu bình thường\r\n\
#   ~tenchuongtrinh.exe        gõ kiểu cũ (không dùng TSF) trong chương trình này\r\n\
#\r\n\
# Phím dùng được: enter, tab, /, `, a-z, 0-9. Lưu file là có hiệu lực ngay.\r\n\
# Đang ở trong game có thể bấm Ctrl+Shift+F8 để thêm hoặc bỏ game đó.\r\n\
\r\n";

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub app: App,
    pub exe: String,
    /// The DLL of the text service may go there, and the user agrees
    pub service_possible: bool,
    /// It has more rights than UniKey: Windows does not show us its keys
    pub elevated: bool,
}

/// Every running program: id and name of the file, lower case. None if Windows does not say.
pub fn running() -> Option<Vec<(u32, String)>> {
    let mut found = Vec::new();
    unsafe {
        let snapshot = windows::core::Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(*snapshot, &mut p).is_ok();
        while more {
            found.push((p.th32ProcessID, wide(&p.szExeFile).to_lowercase()));
            more = Process32NextW(*snapshot, &mut p).is_ok();
        }
    }
    Some(found)
}

pub fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

pub fn class_of(window: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(window, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

pub fn is_fullscreen(window: HWND) -> bool {
    let mut r = RECT::default();
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        !window.is_invalid()
            && GetWindowRect(window, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            && GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
            && r.left <= m.rcMonitor.left
            && r.top <= m.rcMonitor.top
            && r.right >= m.rcMonitor.right
            && r.bottom >= m.rcMonitor.bottom
    }
}

/// Lower case, empty if Windows does not say.
fn path_of(pid: u32) -> String {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let process = windows::core::Owned::new(process);
        match QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) {
            Ok(()) => String::from_utf16_lossy(&buf[..len as usize]).to_lowercase(),
            Err(_) => String::new(),
        }
    }
}

/// None: Windows does not say.
fn is_elevated(pid: u32) -> Option<bool> {
    unsafe {
        let process = windows::core::Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(*process, TOKEN_QUERY, &mut token).ok()?;
        let token = windows::core::Owned::new(token);
        let (mut e, mut size) = (TOKEN_ELEVATION::default(), size_of::<TOKEN_ELEVATION>() as u32);
        let out = Some((&mut e as *mut TOKEN_ELEVATION).cast());
        GetTokenInformation(*token, TokenElevation, out, size, &mut size).ok()?;
        Some(e.TokenIsElevated != 0)
    }
}

/// Windows keeps a list of the games started on this computer for the Game Bar.
fn in_windows_game_list(path: &str) -> bool {
    let list = w!("System\\GameConfigStore\\Children");
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, list, None, KEY_READ, &mut root) != ERROR_SUCCESS {
            return false;
        }
        let root = windows::core::Owned::new(root);
        for i in 0.. {
            let (mut name, mut len) = ([0u16; 256], 256);
            if RegEnumKeyExW(*root, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let mut value = [0u16; 1024];
            let mut size = size_of_val(&value) as u32;
            let (name, out) = (PCWSTR(name.as_ptr()), Some(value.as_mut_ptr().cast()));
            let r = RegGetValueW(*root, name, w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, out, Some(&mut size));
            if r == ERROR_SUCCESS && wide(&value).to_lowercase() == path {
                return true;
            }
        }
    }
    false
}

fn query(window: HWND) -> AppInfo {
    let pid = process_of(window);
    let mut path = path_of(pid);
    if path.is_empty() {
        path = running().unwrap_or_default().into_iter().find(|p| p.0 == pid).map_or(String::new(), |p| p.1);
    }
    let fullscreen = is_fullscreen(window);
    AppInfo {
        exe: path.rsplit('\\').next().unwrap_or("").to_string(),
        window_class: class_of(window),
        fullscreen,
        d3d_fullscreen: fullscreen
            && unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN),
        known_by_windows: in_windows_game_list(&path),
        path,
    }
}

//------------------------------------------------------------------------------
#[derive(Default)]
pub struct Programs {
    file: PathBuf,
    time: Option<SystemTime>,
    rules: Rules,
    /// Games identified by their window, while they run
    seen: Vec<(u32, String)>,
    /// Name of each running program. The list of Windows with the names is slow, so only the
    /// new ones are looked up
    names: HashMap<u32, String>,
    /// When the whole list was read: an id may have been given to another program
    names_time: Option<Instant>,
    /// One of `names` is a game, by its name. None: must be looked at again
    game_by_name: Option<bool>,
    /// Programs where the text service did not answer: the hook types there until the end
    pub silent: Vec<String>,
}

impl Programs {
    pub fn new(folder: &Path, local_data: Option<PathBuf>) -> Programs {
        let mut file = folder.join("ukgame.txt");
        if !file.exists() && std::fs::write(&file, TEMPLATE).is_err() {
            // the folder of the program is read-only
            if let Some(data) = local_data {
                let folder = data.join(crate::prefs::NAME);
                let _ = std::fs::create_dir_all(&folder);
                file = folder.join("ukgame.txt");
            }
        }
        let mut p = Programs { file, ..Programs::default() };
        p.path();
        p.reload();
        p
    }

    /// The file is created again if it was deleted.
    pub fn path(&self) -> &Path {
        if !self.file.exists() {
            let _ = std::fs::write(&self.file, TEMPLATE);
        }
        &self.file
    }

    /// Reads the file again if it was changed.
    fn reload(&mut self) {
        let old = self.time;
        self.read_file();
        if old != self.time {
            self.game_by_name = None;
        }
    }

    fn read_file(&mut self) {
        let time = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        if time.is_none() {
            self.rules = Rules::default();
        } else if time != self.time {
            match std::fs::read(&self.file) {
                Ok(data) => self.rules = Rules::parse(&String::from_utf8_lossy(&data)),
                Err(_) => return,
            }
        }
        self.time = time;
    }

    pub fn identify(&mut self, window: HWND) -> Program {
        self.reload();
        let mut app = App { hwnd: window.0 as isize, ..App::default() };
        if window.is_invalid() {
            return Program { app, ..Program::default() };
        }
        let info = query(window);
        let game = games::decide_game(&info, &self.rules.games);
        app.is_game = game.is_game;
        if app.is_game {
            let me = (process_of(window), info.exe.clone());
            if !self.seen.contains(&me) {
                self.seen.push(me);
            }
        }
        app.fix_autocomplete = games::needs_autocomplete_fix(&info.exe);
        app.pace = games::pace_of(&info, &game);
        for (to, key) in app.chat_keys.iter_mut().zip(game.keys.iter().take(MAX_CHAT_KEYS)) {
            *to = *key;
        }
        let service_possible = !app.is_game
            && info.path.contains('\\')
            && !games::keep_out(&info.path, |f| Path::new(f).exists());
        app.text_service =
            service_possible && !self.rules.no_service.contains(&info.exe) && !self.silent.contains(&info.exe);
        let elevated = is_elevated(process_of(window)) == Some(true) && is_elevated(std::process::id()) == Some(false);
        Program { app, exe: info.exe, service_possible, elevated }
    }

    /// Windows loads the text service into every program while it is selected.
    pub fn game_running(&mut self) -> bool {
        if !self.update_names() {
            return true; // be careful
        }
        self.reload();
        let names = &self.names;
        self.seen.retain(|s| names.get(&s.0) == Some(&s.1));
        // The user may have said since then that it is not a game
        let rules = &self.rules.games;
        let denied = |exe: &str| rules.iter().rev().find(|r| r.exe == exe).is_some_and(|r| !r.is_game);
        let by_name = || names.values().any(|n| games::is_game_by_name(n, rules));
        let known = *self.game_by_name.get_or_insert_with(by_name);
        known || self.seen.iter().any(|s| !denied(&s.1))
    }

    fn update_names(&mut self) -> bool {
        let mut ids = [0u32; 4096];
        let mut size = 0;
        let ok = unsafe { EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids) as u32, &mut size) }.is_ok();
        let ids = &ids[..size as usize / 4];
        let recent = self.names_time.is_some_and(|t| t.elapsed() < Duration::from_secs(60));
        let mut whole = !ok || ids.len() == 4096 || !recent;
        if !whole {
            let before = self.names.len();
            self.names.retain(|id, _| ids.contains(id));
            let mut changed = before != self.names.len();
            for &id in ids {
                if !self.names.contains_key(&id) {
                    let path = path_of(id);
                    whole |= path.is_empty(); // Windows only gives its name in the list
                    self.names.insert(id, path.rsplit('\\').next().unwrap_or("").to_string());
                    changed = true;
                }
            }
            if changed {
                self.game_by_name = None;
            }
        }
        if whole {
            let Some(all) = running() else { return false };
            self.names = all.into_iter().collect();
            self.names_time = Some(Instant::now());
            self.game_by_name = None;
        }
        true
    }

    /// The last rule wins, so the comments and the other lines of the user are kept.
    fn append(&mut self, line: &str) -> bool {
        let file = std::fs::OpenOptions::new().append(true).open(self.path());
        self.time = None;
        file.is_ok_and(|mut f| f.write_all(format!("\r\n{line}").as_bytes()).is_ok())
    }

    /// Game or not? Returns the new state, None if it failed.
    pub fn toggle_game(&mut self, window: HWND) -> Option<bool> {
        let p = self.identify(window);
        if p.exe.is_empty() {
            return None;
        }
        let line = if p.app.is_game {
            format!("!{}", p.exe)
        } else if games::default_chat_keys(&p.exe) == [ukcore::vk::RETURN] {
            format!("{} = enter", p.exe)
        } else {
            p.exe
        };
        self.append(&line).then_some(!p.app.is_game)
    }

    pub fn service_allowed(&self, exe: &str) -> bool {
        !self.rules.no_service.iter().any(|e| e == exe) && !self.silent.iter().any(|e| e == exe)
    }

    pub fn allow_service(&mut self, exe: &str, allow: bool) -> bool {
        self.silent.retain(|e| e != exe);
        if !allow {
            return self.append(&format!("~{exe}"));
        }
        let ok = std::fs::read_to_string(self.path())
            .and_then(|text| std::fs::write(&self.file, games::allow_service(&text, exe)))
            .is_ok();
        self.time = None;
        ok
    }
}

//------------------------------------------------------------------------------
/// Two keyboard programs at the same time would both change the text.
pub fn other_keyboard() -> Option<String> {
    const OTHERS: [&str; 10] = [
        "unikeynt.exe", "unikey.exe", "evkey.exe", "evkey64.exe", "evkey32.exe", "openkey.exe", "openkey64.exe",
        "openkey32.exe", "gotiengviet.exe", "vietkey.exe",
    ];
    // The version of UniKeyGame written in C++
    let old = unsafe { FindWindowW(&HSTRING::from("UniKeyGame MainWnd"), PCWSTR::null()) };
    if old.is_ok_and(|w| !w.is_invalid()) {
        return Some("UniKeyGame (bản cũ)".into());
    }
    running()?.into_iter().map(|p| p.1).find(|name| OTHERS.contains(&name.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program with this name that waits until it is stopped.
    fn start(folder: &Path, name: &str) -> std::process::Child {
        let exe = folder.join(name);
        std::fs::copy("C:\\Windows\\System32\\ping.exe", &exe).unwrap();
        let mut c = std::process::Command::new(exe);
        c.args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
    }

    #[test]
    fn games_that_start_and_end() {
        let name = format!("ukthu{}.exe", std::process::id());
        let folder = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("ukgame.txt"), format!("{name} = enter")).unwrap();
        let mut p = Programs::new(&folder, None);
        let before = p.game_running(); // somebody may be playing now
        let mut game = start(&folder, &name);
        assert!(p.game_running(), "a game was started");
        assert!(p.names_time.unwrap().elapsed() < Duration::from_secs(60) && p.names[&game.id()] == name);

        // the user says that it is not a game
        std::thread::sleep(Duration::from_millis(20)); // the time of the file must change
        std::fs::write(folder.join("ukgame.txt"), format!("!{name}")).unwrap();
        assert_eq!(p.game_running(), before);
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(folder.join("ukgame.txt"), format!("{name} = enter")).unwrap();
        assert!(p.game_running());

        game.kill().unwrap();
        game.wait().unwrap();
        drop(game);
        assert_eq!(p.game_running(), before, "it has ended");

        let start = Instant::now();
        for _ in 0..50 {
            p.game_running();
        }
        println!("{} programs, {:?} each time", p.names.len(), start.elapsed() / 50);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
