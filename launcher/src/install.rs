//! Puts the game in place from the player's GOG copy of MDK: the folder `game` beside the program, with the game's files,
//! the player's saved games and options, and our DLL. The GOG folder is only read.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

use crate::sha256;

/// The 3dfx program of GOG's release. In `game` it comes last, so it is there only if all the rest is.
pub const PROGRAM: &str = "MDK3DFX.EXE";
const EXE_SHA256: &str = "920292c19f6e9115a2b03a0369b964c3d39355a3b477dece3ac9f6e9fbc3bc5d";
const DLL: &str = "glide2x.dll";
/// Folders with the game's own files.
const DATA: [&str; 4] = ["FALL3D", "MISC", "STREAM", "TRAVERSE"];

static DLL_BYTES: &[u8] = include_bytes!(env!("MDK_DLL"));
/// The CRT filters (a file made elsewhere: README).
const FILTERS: &str = "crt-shaders.pak";
static FILTER_BYTES: &[u8] = include_bytes!(env!("MDK_PAK"));

/// For the window: thousandths done, and what is being done.
pub static DONE: AtomicU32 = AtomicU32::new(0);
pub static DOING: Mutex<String> = Mutex::new(String::new());
fn doing(text: &str) {
    *DOING.lock().unwrap() = text.into();
}

type Result<T> = std::result::Result<T, String>;

fn at<E: std::fmt::Display>(path: &Path) -> impl Fn(E) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

pub fn installed(game: &Path) -> bool {
    game.join(PROGRAM).is_file()
}

/// GOG's installer of MDK (not of MDK2).
fn is_setup(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_ascii_lowercase();
    name.starts_with("setup_mdk") && !name.starts_with("setup_mdk2") && !name.starts_with("setup_mdk_2") && name.ends_with(".exe")
}
const SETUP: &str = "This is GOG's installer. Please run it first; then start MDK Enhanced again.";

/// The folder of a GOG copy, checked: from the folder itself or a file in it.
pub fn check(chosen: &Path) -> Result<PathBuf> {
    let folder = if chosen.is_dir() { chosen } else { chosen.parent().unwrap_or(chosen) };
    let program = folder.join(PROGRAM);
    if !program.is_file() {
        return Err(if is_setup(chosen) { SETUP.into() } else { format!("There is no {PROGRAM} here. Please choose the one in the folder where GOG installed MDK.") });
    }
    let exe = std::fs::read(&program).map_err(at(&program))?;
    if sha256::hex(&sha256::sha256(&exe)) != EXE_SHA256 {
        return Err("This is not the MDK3DFX.EXE of GOG's MDK, the only version this program knows.".into());
    }
    match DATA.iter().find(|d| !folder.join(d).is_dir()) {
        Some(d) => Err(format!("The folder {d} is missing beside this {PROGRAM}. Please repair or reinstall MDK with GOG.")),
        None => Ok(folder.into()),
    }
}

/// Where a GOG copy may be: beside this program, where GOG says, where GOG installs.
pub fn places(here: &Path) -> Vec<PathBuf> {
    let mut all = vec![here.to_path_buf()];
    let mut beside: Vec<PathBuf> = std::fs::read_dir(here).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.ends_with("game")).collect();
    beside.sort();
    all.extend(beside);
    let mut path = [0u16; 1024];
    let mut size = size_of_val(&path) as u32;
    // (6: MDK's number there)
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\WOW6432Node\\GOG.com\\Games\\6"), w!("path"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr().cast()), Some(&mut size)) };
    if read.is_ok() {
        all.push(String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0).unwrap_or(0)]).into());
    }
    all.extend(["C:\\GOG Games\\MDK", "C:\\Program Files (x86)\\GOG Galaxy\\Games\\MDK", "D:\\GOG Games\\MDK"].map(PathBuf::from));
    all.retain(|p| !p.as_os_str().is_empty());
    all
}

/// The first of the folders with a GOG copy. Err: only copies that cannot be used, or GOG's installer, and why.
pub fn find(folders: &[PathBuf]) -> Result<Option<PathBuf>> {
    let mut problem = None;
    for folder in folders.iter().filter(|f| f.join(PROGRAM).is_file()) {
        match check(folder) {
            Ok(from) => return Ok(Some(from)),
            Err(e) => drop(problem.get_or_insert(format!("{}\n{e}", folder.display()))),
        }
    }
    if let (None, Some(here)) = (&problem, folders.first()) {
        let setup = std::fs::read_dir(here).into_iter().flatten().flatten().map(|e| e.path()).find(|p| is_setup(p));
        problem = setup.map(|p| format!("{}\n{SETUP}", p.display()));
    }
    problem.map_or(Ok(None), Err)
}

/// Written under another name first: a file with the right name is whole.
fn write(to: &Path, data: &[u8]) -> Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(at(dir))?;
    }
    let part = to.with_extension("part");
    std::fs::write(&part, data).and_then(|()| std::fs::rename(&part, to)).map_err(at(to))
}

/// All files below `folder`, as paths from `from`, with their sizes.
fn files(from: &Path, folder: &str, all: &mut Vec<(PathBuf, u64)>) -> Result<()> {
    let dir = from.join(folder);
    for e in std::fs::read_dir(&dir).map_err(at(&dir))? {
        let e = e.map_err(at(&dir))?;
        let path = format!("{folder}/{}", e.file_name().to_string_lossy());
        let about = std::fs::metadata(e.path()).map_err(at(&e.path()))?;
        if about.is_dir() { files(from, &path, all)? } else { all.push((path.into(), about.len())) }
    }
    Ok(())
}

pub fn install(from: &Path, game: &Path) -> Result<()> {
    DONE.store(0, Relaxed);
    doing("Copying the game");
    let mut data = Vec::new();
    for folder in DATA {
        files(from, folder, &mut data)?;
    }
    let all = data.iter().map(|f| f.1).sum::<u64>().max(1);
    let mut done = 0;
    for (path, size) in &data {
        let (old, new) = (from.join(path), game.join(path));
        if !std::fs::metadata(&new).is_ok_and(|m| m.len() == *size) {
            write(&new, &std::fs::read(&old).map_err(at(&old))?)?;
        }
        done += size;
        DONE.store((done * 1000 / all) as u32, Relaxed);
    }
    doing("Copying your saved games");
    // (the game writes in both, and does not make them)
    for folder in ["Saves", "Scratch"] {
        let dir = game.join(folder);
        std::fs::create_dir_all(&dir).map_err(at(&dir))?;
    }
    let mut own = vec![(PathBuf::from("MDK.CFG"), 0)];
    if from.join("Saves").is_dir() {
        files(from, "Saves", &mut own)?;
    }
    // (never over what is there already)
    for (path, _) in own.iter().filter(|(p, _)| from.join(p).is_file() && !game.join(p).exists()) {
        let old = from.join(path);
        write(&game.join(path), &std::fs::read(&old).map_err(at(&old))?)?;
    }
    doing("Finishing");
    let program = from.join(PROGRAM);
    write(&game.join(PROGRAM), &std::fs::read(&program).map_err(at(&program))?)
}

/// The game copies two files of the level it plays to `Scratch`, and takes what is there for whole: closed during that,
/// it crashed at every later start. Unless both are as long as those of one level they go, and it copies them again.
fn whole_level(game: &Path) -> Result<()> {
    let size = |p: PathBuf| std::fs::metadata(p).ok().map(|m| m.len());
    let copies = ["MTO", "SNO"].map(|e| game.join("Scratch").join(format!("TLEVEL.{e}")));
    let now = copies.clone().map(size);
    let level = |n: u32| ["MTO", "SNI"].map(|e| size(game.join(format!("TRAVERSE/LEVEL{n}/LEVEL{n}O.{e}"))));
    if now != [None, None] && !(3..=8).any(|n| level(n) == now) {
        for file in copies.iter().filter(|f| f.exists()) {
            std::fs::remove_file(file).map_err(at(file))?;
        }
    }
    Ok(())
}

/// The game's program is as it was, and our DLL is this version's (every start: an update needs no more).
pub fn prepare(game: &Path) -> Result<()> {
    let program = game.join(PROGRAM);
    let exe = std::fs::read(&program).map_err(at(&program))?;
    if sha256::hex(&sha256::sha256(&exe)) != EXE_SHA256 {
        return Err(format!("{} is damaged. Please delete it and start again: it is copied anew from your GOG copy.", program.display()));
    }
    whole_level(game)?;
    for (name, data) in [(DLL, DLL_BYTES), (FILTERS, FILTER_BYTES)] {
        let to = game.join(name);
        // (built without the filters)
        if !data.is_empty() && std::fs::read(&to).ok().as_deref() != Some(data) {
            write(&to, data)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mdke-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn setups() {
        assert!(is_setup(Path::new("C:/x/setup_mdk_1.0_hotfix_(56405).exe")));
        for p in ["setup_mdk2_1.0.exe", "setup_mdk_2_1.0.exe", "MDK3DFX.EXE", "setup_mdk.txt"] {
            assert!(!is_setup(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn problems() {
        let d = folder("problems");
        assert_eq!(find(&[d.clone()]), Ok(None));
        std::fs::write(d.join("setup_mdk_1.0.exe"), b"x").unwrap();
        assert!(find(&[d.clone()]).unwrap_err().contains(SETUP));
        assert!(check(&d.join("setup_mdk_1.0.exe")).unwrap_err().contains("installer"));
        std::fs::write(d.join(PROGRAM), b"another").unwrap();
        assert!(find(&[d.clone()]).unwrap_err().contains("not the MDK3DFX.EXE"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn levels() {
        let d = folder("levels");
        for (p, n) in [("TRAVERSE/LEVEL3/LEVEL3O.MTO", 30), ("TRAVERSE/LEVEL3/LEVEL3O.SNI", 31), ("TRAVERSE/LEVEL4/LEVEL4O.MTO", 40), ("TRAVERSE/LEVEL4/LEVEL4O.SNI", 41)] {
            write(&d.join(p), &vec![0; n]).unwrap();
        }
        let (a, b) = (d.join("Scratch/TLEVEL.MTO"), d.join("Scratch/TLEVEL.SNO"));
        for (m, s, kept) in [(30, 31, true), (40, 41, true), (30, 41, false), (30, 12, false)] {
            write(&a, &vec![0; m]).unwrap();
            write(&b, &vec![0; s]).unwrap();
            whole_level(&d).unwrap();
            assert_eq!((a.exists(), b.exists()), (kept, kept), "{m} {s}");
        }
        write(&a, &[0; 30]).unwrap();
        whole_level(&d).unwrap();
        assert!(!a.exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn copies() {
        let (from, game) = (folder("from"), folder("to"));
        for (p, text) in [("FALL3D/A", "1"), ("MISC/FLIC/B", "22"), ("STREAM/C", "3"), ("TRAVERSE/LEVEL3/D", "4"), ("Saves/1.SAV", "old"), ("Saves/2.SAV", "two"), ("MDK.CFG", "cfg"), (PROGRAM, "exe"), ("ddraw.dll", "no")] {
            write(&from.join(p), text.as_bytes()).unwrap();
        }
        write(&game.join("Saves/1.SAV"), b"mine").unwrap();
        // (left half done by a copy that was stopped)
        write(&game.join("MISC/FLIC/B"), b"2").unwrap();
        assert!(!installed(&game));
        install(&from, &game).unwrap();
        assert!(installed(&game) && game.join("Scratch").is_dir() && !game.join("ddraw.dll").exists());
        for (p, text) in [("MISC/FLIC/B", "22"), ("TRAVERSE/LEVEL3/D", "4"), ("Saves/1.SAV", "mine"), ("Saves/2.SAV", "two"), ("MDK.CFG", "cfg")] {
            assert_eq!(std::fs::read_to_string(game.join(p)).unwrap(), text, "{p}");
        }
        // (another program than GOG's is not started)
        assert!(prepare(&game).unwrap_err().contains("damaged"));
        std::fs::remove_dir_all(from).unwrap();
        std::fs::remove_dir_all(game).unwrap();
    }
}
