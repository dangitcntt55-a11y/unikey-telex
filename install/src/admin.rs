//! The part of the administrator: the files, the text service, the Start menu and the list of
//! programs in the settings of Windows.

use crate::*;
use std::fs;
use std::io::{Error, Result};
use std::path::Path;
use windows::core::{s, w, Interface};
use windows::Win32::Foundation::{FreeLibrary, E_FAIL};
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

/// Where things go. A test uses the registry of the user and a folder of its own.
pub struct Place {
    pub folder: PathBuf,
    menu: PathBuf,
    root: HKEY,
    /// In the list of programs of Windows
    entry: String,
}

/// Files that may be in the folder. The list of games is there if the program had the rights of
/// an administrator.
const FILES: [&str; 6] = [EXE, DLL, GUIDE, SOURCES, LICENSES, "ukgame.txt"];

impl Place {
    pub fn get() -> Option<Place> {
        if TEST {
            let folder = known_folder(&FOLDERID_LocalAppData)?.join(format!("{NAME}-cai"));
            return Some(Place::in_folder(&folder, &settings_key()));
        }
        Some(Place {
            folder: known_folder(&FOLDERID_ProgramFiles)?.join(TITLE),
            menu: known_folder(&FOLDERID_CommonPrograms)?,
            root: HKEY_LOCAL_MACHINE,
            entry: format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{TITLE}"),
        })
    }

    fn in_folder(folder: &Path, key: &str) -> Place {
        Place { folder: folder.into(), menu: folder.with_extension("menu"), root: HKEY_CURRENT_USER, entry: format!("{key}\\Entry") }
    }

    pub fn exe(&self) -> PathBuf {
        self.folder.join(EXE)
    }

    fn shortcut(&self) -> PathBuf {
        self.menu.join(format!("{TITLE}.lnk"))
    }

    /// The version that is installed.
    pub fn version(&self) -> Option<String> {
        read_text(self.root, &self.entry, Some("DisplayVersion")).filter(|_| self.exe().exists())
    }
}

//------------------------------------------------------------------------------
// The text service

fn dll_key() -> (HKEY, String) {
    if TEST {
        (HKEY_CURRENT_USER, format!("{}\\Dll", settings_key()))
    } else {
        (HKEY_LOCAL_MACHINE, format!("Software\\Classes\\CLSID\\{{{CLASS:?}}}\\InprocServer32"))
    }
}

pub fn registered_dll() -> Option<PathBuf> {
    let (root, key) = dll_key();
    read_text(root, &key, None).map(PathBuf::from)
}

/// Calls a function of the DLL without arguments.
fn call(dll: &Path, function: windows::core::PCSTR) -> windows::core::Result<()> {
    unsafe {
        let module = LoadLibraryW(&HSTRING::from(dll))?;
        let f = GetProcAddress(module, function).ok_or(E_FAIL)?;
        let f: extern "system" fn() -> windows::core::HRESULT = std::mem::transmute(f);
        let r = f().ok();
        let _ = FreeLibrary(module);
        r
    }
}

fn register(dll: &Path, on: bool) -> Result<()> {
    if TEST {
        let (root, key) = dll_key();
        if on {
            write_text(root, &key, None, &dll.to_string_lossy());
        } else {
            delete_key(root, &key);
        }
        return Ok(());
    }
    call(dll, if on { s!("DllRegisterServer") } else { s!("DllUnregisterServer") }).map_err(|e| Error::other(e.message()))
}

/// Only the text service, from the folder of a program that was not installed.
pub fn install_service(p: &Place, new: &Path) -> Result<()> {
    let dll = p.folder.join(DLL);
    // Nothing is written if it is the same file: the installed program has it already
    write_new(&p.folder, DLL, &fs::read(new)?)?;
    register(&dll, true)?;
    // The folder of the first versions. The program that removed the one in C++ also removed
    // this one when both were there
    if !TEST {
        let old = p.folder.with_file_name("UniKeyTSF");
        let _ = move_away(&old, DLL);
        clean(&old, false);
    }
    Ok(())
}

pub fn remove_service(p: &Place) -> Result<()> {
    let dll = p.folder.join(DLL);
    if dll.exists() {
        register(&dll, false)?;
        // The installed program needs it to add the service again
        if !p.exe().exists() {
            move_away(&p.folder, DLL)?;
        }
    }
    clean(&p.folder, false);
    Ok(())
}

//------------------------------------------------------------------------------
// The files

/// The programs still use the old file: it can be renamed, but not deleted.
fn move_away(folder: &Path, name: &str) -> Result<()> {
    let file = folder.join(name);
    if !file.exists() {
        return Ok(());
    }
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
    fs::rename(&file, folder.join(format!("cu-{now}.tmp")))
}

fn write_new(folder: &Path, name: &str, data: &[u8]) -> Result<()> {
    fs::create_dir_all(folder)?;
    if fs::read(folder.join(name)).is_ok_and(|old| old == data) {
        return Ok(());
    }
    move_away(folder, name)?;
    fs::write(folder.join(name), data)
}

/// Deletes the old files that nobody uses any more, and the folder if it is empty. `at_restart`:
/// Windows deletes the others when it starts. Returns true if there is nothing left.
fn clean(folder: &Path, at_restart: bool) -> bool {
    let later = |path: &Path| {
        if at_restart {
            let _ = unsafe { MoveFileExW(&HSTRING::from(path), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
    };
    for f in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("cu-") && name.ends_with(".tmp") && fs::remove_file(f.path()).is_err() {
            later(&f.path());
        }
    }
    if fs::remove_dir(folder).is_err() && folder.exists() {
        later(folder); // it is only deleted if it is empty then
        return false;
    }
    true
}

fn make_shortcut(p: &Place) -> windows::core::Result<()> {
    let _ = fs::create_dir_all(&p.menu);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(p.exe().as_path()))?;
        link.SetWorkingDirectory(&HSTRING::from(p.folder.as_path()))?;
        link.SetDescription(w!("Bộ gõ tiếng Việt Telex"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(p.shortcut().as_path()), true)
    }
}

/// Everything, also over an older version that is running.
pub fn install_program(p: &Place, files: &[(&str, &[u8])], version: &str) -> Result<()> {
    for (name, data) in files {
        write_new(&p.folder, name, data)?;
    }
    install_service(p, &p.folder.join(DLL))?;
    clean(&p.folder, false);
    let exe = p.exe();
    let size: usize = files.iter().map(|f| f.1.len()).sum::<usize>() / 1024;
    let texts = [
        ("DisplayName", TITLE.to_string()),
        ("DisplayVersion", version.to_string()),
        ("DisplayIcon", exe.display().to_string()),
        ("Comments", "Bản viết lại từ UniKey của Phạm Kim Long, không phải bản chính thức".to_string()),
        ("InstallLocation", p.folder.display().to_string()),
        ("UninstallString", format!("\"{}\" {UNINSTALL}", exe.display())),
    ];
    let mut ok = texts.iter().all(|(name, text)| write_text(p.root, &p.entry, Some(name), text));
    for (name, value) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size as u32)] {
        let data = Some((&value as *const u32).cast());
        ok &= unsafe { RegSetKeyValueW(p.root, &HSTRING::from(&p.entry), name, REG_DWORD.0, data, 4) } == ERROR_SUCCESS;
    }
    if !ok {
        return Err(Error::other("registry"));
    }
    make_shortcut(p).map_err(|e| Error::other(e.message()))?;
    // Windows remembers the pictures of the older version
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

/// The text service first: Windows must not look for a file that is not there. Returns true if
/// nothing is left until Windows starts again.
pub fn remove_program(p: &Place) -> Result<bool> {
    let dll = p.folder.join(DLL);
    if dll.exists() {
        register(&dll, false)?;
    }
    for name in FILES {
        move_away(&p.folder, name)?;
    }
    let _ = fs::remove_file(p.shortcut());
    delete_key(p.root, &p.entry);
    Ok(clean(&p.folder, true))
}

//------------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> Place {
        let folder = std::env::temp_dir().join(format!("ukinstall-{}-{name}", std::process::id()));
        Place::in_folder(&folder, &format!("Software\\PkLong\\UniKeyThu-{}-{name}", std::process::id()))
    }

    fn names(p: &Place) -> Vec<String> {
        let mut n: Vec<String> =
            fs::read_dir(&p.folder).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into()).collect();
        n.sort();
        n
    }

    #[test]
    fn a_file_in_use_is_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = place("replace");
        write_new(&p.folder, "a", b"old").unwrap();
        // Like a DLL in a program: it may be renamed, but not written
        let user = fs::OpenOptions::new().read(true).share_mode(1 | 4).open(p.folder.join("a")).unwrap();
        write_new(&p.folder, "a", b"new").unwrap();
        assert_eq!(fs::read(p.folder.join("a")).unwrap(), b"new");
        assert_eq!(names(&p).len(), 2);
        write_new(&p.folder, "a", b"new").unwrap();
        assert_eq!(names(&p).len(), 2, "the same file is not written again");
        drop(user);
        assert!(!clean(&p.folder, false), "a file of the program is there");
        assert_eq!(names(&p), ["a"]);
        fs::write(p.folder.join("cua toi.tmp"), "").unwrap();
        move_away(&p.folder, "a").unwrap();
        clean(&p.folder, false);
        assert_eq!(names(&p), ["cua toi.tmp"], "files of somebody else stay");
        fs::remove_dir_all(&p.folder).unwrap();
    }

    #[test]
    fn shortcut() {
        let p = place("shortcut");
        write_new(&p.folder, EXE, b"exe").unwrap();
        make_shortcut(&p).unwrap();
        assert!(fs::metadata(p.shortcut()).unwrap().len() > 100);
        fs::remove_dir_all(&p.folder).unwrap();
        fs::remove_dir_all(&p.menu).unwrap();
    }
}
