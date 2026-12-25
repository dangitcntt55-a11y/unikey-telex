//! Tells if the program in the foreground is a game, and how to type in the others.
//!
//! Only the name of the program and its window are looked at. The process of a game is never
//! opened for reading, and nothing is loaded into it.

use crate::hook::{Pace, MAX_CHAT_KEYS};
use crate::vk;

const KNOWN_GAMES: &[(&str, &str)] = &[
    ("league of legends.exe", "enter"),
    ("valorant-win64-shipping.exe", "enter"),
    ("dota2.exe", "enter"),
    ("cs2.exe", "y u"),
    ("csgo.exe", "y u"),
    ("left4dead2.exe", "y u"),
    ("left4dead.exe", "y u"),
    ("hl2.exe", "y u"),
    ("hl.exe", "y u"),
    ("tslgame.exe", "enter"),
    ("deltaforceclient-win64-shipping.exe", "enter"),
    ("fortniteclient-win64-shipping.exe", "enter"),
    ("overwatch.exe", "enter"),
    ("r5apex.exe", "enter"),
    ("r5apex_dx12.exe", "enter"),
    ("gta5.exe", "t y"),
    ("gta5_enhanced.exe", "t y"),
    ("gta_sa.exe", "t"),
    ("rocketleague.exe", "t y"),
    ("robloxplayerbeta.exe", "/"),
    ("minecraft.windows.exe", "t enter /"),
    ("genshinimpact.exe", "enter"),
    ("crossfire.exe", "enter"),
    ("fczf.exe", "enter"),
    ("wow.exe", "enter /"),
    ("war3.exe", "enter"),
    ("warcraft iii.exe", "enter"),
    ("aoe2de_s.exe", "enter"),
    ("empires2.exe", "enter"),
    ("factorio.exe", "enter `"),
    ("terraria.exe", "enter"),
];

/// Never games, whatever their window looks like.
const NOT_GAMES: &[&str] = &[
    // launchers and voice chats
    "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "leagueclient.exe",
    "leagueclientux.exe", "riotclientservices.exe", "riotclientux.exe", "riot client.exe", "battle.net.exe",
    "garena.exe", "prismlauncher.exe", "discord.exe", "eadesktop.exe", "ubisoftconnect.exe", "upc.exe",
    "galaxyclient.exe",
    // browsers
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "browser.exe",
    "coccoc.exe", "arc.exe",
    // players, presentations
    "vlc.exe", "mpc-hc64.exe", "mpc-be64.exe", "mpv.exe", "potplayermini64.exe", "powerpnt.exe", "obs64.exe",
    // tools made with a game engine
    "unrealeditor.exe", "ue4editor.exe", "unity.exe", "unity hub.exe", "godot.exe", "blender.exe",
    "wallpaper64.exe", "wallpaper32.exe",
    // system
    "explorer.exe", "code.exe", "windowsterminal.exe", "lockapp.exe", "applicationframehost.exe",
];

/// Programs that select a suggestion after the caret while you type.
const AUTOCOMPLETING: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "browser.exe",
    "coccoc.exe", "arc.exe", "excel.exe",
    // Run dialog, address bar of the folders, Start menu
    "explorer.exe", "searchhost.exe", "searchapp.exe",
];

/// Programs whose window does not tell that they are made of web pages, and terminals.
const SPLIT: &[&str] = &["desktopeditors.exe", "editors.exe", "firefox.exe", "windowsterminal.exe"];

const GAME_ENGINES: &[&str] =
    &["UnrealWindow", "UnityWndClass", "Valve001", "RiotWindowClass", "LWJGL", "grcWindow", "CryENGINE"];

const GAME_FOLDERS: &[&str] =
    &["\\steamapps\\common\\", "\\xboxgames\\", "\\epic games\\", "\\riot games\\", "\\garena\\"];

/// Next to a program they mean that it is a game, or that an anti-cheat watches it.
const GAME_FILES: &[&str] = &[
    "UnityPlayer.dll", "steam_api64.dll", "steam_api.dll", "EasyAntiCheat", "EasyAntiCheat_EOS", "BattlEye",
    "GameGuard", "AntiCheatExpert",
];

//------------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
pub struct GameRule {
    /// Lower case, without path
    pub exe: String,
    pub is_game: bool,
    /// Chat keys. Empty: use the default ones
    pub keys: Vec<u8>,
    /// Corrections must be sent slowly, see `Pace::Frames`
    pub slow: bool,
}

/// What is known about a window.
#[derive(Clone, Debug, Default)]
pub struct AppInfo {
    /// Full path of the program, lower case
    pub path: String,
    pub exe: String,
    pub window_class: String,
    /// It covers the whole monitor, without title bar
    pub fullscreen: bool,
    /// Exclusive full screen
    pub d3d_fullscreen: bool,
    /// In the list of games of Windows (Game Bar)
    pub known_by_windows: bool,
}

#[derive(Debug, PartialEq)]
pub struct Decision {
    pub is_game: bool,
    pub keys: Vec<u8>,
    pub slow: bool,
}

/// The file ukgame.txt.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub games: Vec<GameRule>,
    /// Programs where the user does not want the text service
    pub no_service: Vec<String>,
}

fn parse_keys(text: &str) -> Vec<u8> {
    let mut keys = Vec::new();
    for word in text.to_lowercase().split([' ', '\t', ',']) {
        let key = match (word, word.as_bytes()) {
            ("enter", _) => vk::RETURN,
            ("tab", _) => vk::TAB,
            ("/", _) => vk::OEM_2,
            ("`", _) => vk::OEM_3,
            (_, [c]) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
            _ => continue,
        };
        if keys.len() < MAX_CHAT_KEYS {
            keys.push(key);
        }
    }
    keys
}

fn trim(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\r', '\n', '\u{FEFF}']).trim_end_matches([' ', '\t', '\r', '\n'])
}

/// A line like `game.exe = enter y /` or `!program.exe`.
pub fn parse_rule(line: &str) -> Option<GameRule> {
    let mut line = trim(line);
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut rule = GameRule { exe: String::new(), is_game: true, keys: Vec::new(), slow: false };
    if let Some(rest) = line.strip_prefix('!') {
        rule.is_game = false;
        line = trim(rest);
    }
    if let Some((exe, keys)) = line.split_once('=') {
        rule.keys = parse_keys(keys);
        rule.slow = keys.to_lowercase().split([' ', '\t', ',', '\r']).any(|w| w == "cham");
        line = trim(exe);
    }
    rule.exe = line.to_lowercase();
    (!rule.exe.is_empty()).then_some(rule)
}

/// A line like `~program.exe`.
pub fn parse_no_service(line: &str) -> Option<String> {
    let exe = trim(trim(line).strip_prefix('~')?).to_lowercase();
    (!exe.is_empty()).then_some(exe)
}

impl Rules {
    pub fn parse(text: &str) -> Rules {
        let mut rules = Rules::default();
        for line in text.split('\n') {
            if trim(line).starts_with('~') {
                rules.no_service.extend(parse_no_service(line));
            } else if let Some(rule) = parse_rule(line) {
                rules.games.push(rule);
            }
        }
        rules
    }
}

/// The text of the file without the lines `~exe`.
pub fn allow_service(text: &str, exe: &str) -> String {
    text.split_inclusive('\n').filter(|l| parse_no_service(l).is_none_or(|e| e != exe)).collect()
}

pub fn default_chat_keys(exe: &str) -> Vec<u8> {
    match KNOWN_GAMES.iter().find(|g| g.0 == exe) {
        Some(g) => parse_keys(g.1),
        None if is_java(exe) => parse_keys("t /"), // Minecraft
        None => parse_keys("enter"),
    }
}

fn is_java(exe: &str) -> bool {
    matches!(exe, "javaw.exe" | "java.exe")
}

pub fn decide_game(info: &AppInfo, rules: &[GameRule]) -> Decision {
    let exe = info.exe.as_str();
    let default_keys = default_chat_keys(exe);
    // the last rule wins
    if let Some(r) = rules.iter().rev().find(|r| r.exe == exe) {
        let keys = if r.keys.is_empty() { default_keys } else { r.keys.clone() };
        return Decision { is_game: r.is_game, keys, slow: r.slow };
    }
    let class = info.window_class.as_str();
    let glfw = class.starts_with("GLFW");
    let is_game = !exe.is_empty()
        && !NOT_GAMES.contains(&exe)
        && (KNOWN_GAMES.iter().any(|g| g.0 == exe)
            || info.known_by_windows
            || info.d3d_fullscreen
            || GAME_ENGINES.contains(&class)
            || (is_java(exe) && glfw)
            // Many programs that are not games look like this in a window
            || (info.fullscreen && (class == "SDL_app" || glfw || GAME_FOLDERS.iter().any(|f| info.path.contains(f)))));
    Decision { is_game, keys: default_keys, slow: false }
}

/// For a program without window: only its name is known.
pub fn is_game_by_name(exe: &str, rules: &[GameRule]) -> bool {
    let exe = exe.to_lowercase();
    decide_game(&AppInfo { path: exe.clone(), exe, ..AppInfo::default() }, rules).is_game
}

pub fn needs_autocomplete_fix(exe: &str) -> bool {
    AUTOCOMPLETING.contains(&exe)
}

pub fn pace_of(info: &AppInfo, game: &Decision) -> Pace {
    if game.is_game {
        if game.slow { Pace::Frames } else { Pace::Split }
    } else if info.window_class.starts_with("Chrome_WidgetWin_") || SPLIT.contains(&info.exe.as_str()) {
        Pace::Split
    } else {
        Pace::Fast
    }
}

/// The edit control that is as old as Windows: the name of a file in Explorer, "Run", "File
/// name"... It knows nothing of TSF. Windows pretends that it does: it shows the word in a window
/// of its own next to the caret, without replacing what is selected, and puts it into the control
/// when the program has already treated the key after it. Enter then keeps the old name. Every key
/// is treated at once there, so nothing is doubled if the hook types.
///
/// `class`: from RealGetWindowClass. It knows the control behind the name that a program gives to
/// its own kind of it, but not if the control is the one of the newer look: WinForms, Delphi and
/// Visual Basic are told by their names.
///
/// Not passwords: the text service leaves them alone, and nobody would see that the hook does not.
/// Nor where letters are refused: a Backspace of the hook would delete something else.
pub fn is_old_edit(class: &str, style: u32) -> bool {
    const PASSWORD: u32 = 0x20;
    const READ_ONLY: u32 = 0x800;
    const NUMBER: u32 = 0x2000;
    const NAMES: &[&str] = &[
        "edit", "tedit", "tmemo", "tmaskedit", "tlabelededit", "tbuttonededit", "tdbedit", "tdbmemo", "thunderrt6textbox",
    ];
    let class = class.to_ascii_lowercase();
    (NAMES.contains(&class.as_str()) || class.starts_with("windowsforms10.edit."))
        && style & (PASSWORD | READ_ONLY | NUMBER) == 0
}

/// Must the text service stay out of this program? The DLL itself refuses to be loaded there.
/// `path`: full path of the program. `exists`: is there such a file or folder?
pub fn keep_out(path: &str, exists: impl Fn(&str) -> bool) -> bool {
    let lower = path.to_lowercase();
    let exe = lower.rsplit('\\').next().unwrap_or("");
    if exe.is_empty()
        || exe.ends_with("-win64-shipping.exe")
        || KNOWN_GAMES.iter().any(|g| g.0 == exe)
        || GAME_FOLDERS.iter().any(|f| lower.contains(f))
    {
        return true;
    }
    // The same length: to_lowercase() may change it for a few letters
    let folder = path.rsplit_once('\\').map_or("", |p| p.0);
    GAME_FILES.iter().any(|f| exists(&format!("{folder}\\{f}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_file() {
        let r = Rules::parse("\u{FEFF}# x\r\nabc.exe = t cham\r\n ~Foo.exe \r\n!b.exe\r\n~\r\n");
        assert_eq!(r.no_service, ["foo.exe"]);
        assert_eq!(r.games.len(), 2);
        assert_eq!((r.games[0].keys.as_slice(), r.games[0].slow), (&b"T"[..], true));
        assert!(!r.games[1].is_game && !r.games[1].slow);
    }

    #[test]
    fn allowing_the_service_again() {
        let text = "# ~a.exe\r\n~A.exe\r\n~b.exe\r\na.exe = t\r\n ~ a.exe";
        assert_eq!(allow_service(text, "a.exe"), "# ~a.exe\r\n~b.exe\r\na.exe = t\r\n");
    }

    #[test]
    fn where_the_dll_must_not_go() {
        let no = |_: &str| false;
        for path in [
            "C:\\Riot Games\\Riot Client\\RiotClientServices.exe",
            "D:\\SteamLibrary\\steamapps\\common\\X\\x.exe",
            "E:\\g\\X\\Binaries\\Win64\\Foo-Win64-Shipping.exe",
            "C:\\g\\cs2.exe",
            "",
        ] {
            assert!(keep_out(path, no), "{path}");
        }
        for path in [
            "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
            "C:\\Users\\x\\AppData\\Local\\Discord\\app-1\\Discord.exe",
            "C:\\Windows\\explorer.exe",
        ] {
            assert!(!keep_out(path, no), "{path}");
        }
        assert!(keep_out("C:\\Ă\\a.exe", |f| f == "C:\\Ă\\UnityPlayer.dll"));
    }

    #[test]
    fn old_edit_controls() {
        for class in ["Edit", "EDIT", "WindowsForms10.EDIT.app.0.141b42a_r9_ad1", "WindowsForms10.Edit.app.0.2bf8098_r3_ad1", "TEdit", "TMemo"] {
            assert!(is_old_edit(class, 0x5001_0080), "{class}");
        }
        // These have their own TSF: Notepad, WordPad, the browsers
        for class in [
            "", "RICHEDIT50W", "RichEditD2DPT", "RichEdit20W", "Chrome_WidgetWin_1", "DirectUIHWND", "TRichEdit",
            "WindowsForms10.RichEdit20W.app.0.141b42a_r9_ad1", "WindowsForms10.Window.8.app.0.141b42a_r9_ad1", "Scintilla",
        ] {
            assert!(!is_old_edit(class, 0), "{class}");
        }
        for (style, what) in [(0x20, "password"), (0x800, "read only"), (0x2000, "digits")] {
            assert!(!is_old_edit("Edit", 0x5001_0080 | style), "{what}");
        }
    }

    #[test]
    fn pace() {
        let info = |exe: &str, class: &str| AppInfo {
            exe: exe.into(),
            path: exe.into(),
            window_class: class.into(),
            ..AppInfo::default()
        };
        let pace = |i: &AppInfo, rules: &[GameRule]| pace_of(i, &decide_game(i, rules));
        assert_eq!(pace(&info("discord.exe", "Chrome_WidgetWin_1"), &[]), Pace::Split);
        assert_eq!(pace(&info("notepad.exe", "Notepad"), &[]), Pace::Fast);
        assert_eq!(pace(&info("cs2.exe", "SDL_app"), &[]), Pace::Split);
        assert_eq!(pace(&info("cs2.exe", "SDL_app"), &[parse_rule("cs2.exe = y cham").unwrap()]), Pace::Frames);
    }
}
