//! What is in a folder of the shell: files, but also drives and the pages of the Control Panel.
use crate::jump::far;
use crate::util::take;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows::core::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_HIDDEN, SFGAO_STREAM};
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// A path, or a `shell:` address.
    pub opens: String,
    /// Has contents of its own to show. Archives count as files.
    pub folder: bool,
    /// The key of its picture; empty where fetching one could take long.
    pub icon: String,
}

/// More than this is not looked through in a menu.
const MAX: usize = 400;

/// The contents of a path or a `shell:` address, folders first; hidden things are left out. Slow: runs on a worker thread.
pub fn list(place: &str) -> Vec<Entry> {
    read(place).unwrap_or_default()
}
fn read(place: &str) -> Result<Vec<Entry>> {
    let mut out: Vec<Entry> = vec![];
    // Drives stay in the order of Windows.
    let mut files = false;
    unsafe {
        let from: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(place), None)?;
        let all: IEnumShellItems = from.BindToHandler(None, &BHID_EnumItems)?;
        while out.len() < MAX {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let Ok(path) = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) else { continue };
            let path = take(path);
            // Asking a network drive for more than its name can take seconds.
            let drive = path.ends_with(":\\");
            let has = if drive { SFGAO_FOLDER } else { i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM | SFGAO_HIDDEN | SFGAO_FILESYSTEM).unwrap_or(SFGAO_FLAGS(0)) };
            let is = |f: SFGAO_FLAGS| has.0 & f.0 != 0;
            if is(SFGAO_HIDDEN) {
                continue;
            }
            let Ok(name) = i.GetDisplayName(SIGDN_NORMALDISPLAY) else { continue };
            let name = take(name);
            files |= is(SFGAO_FILESYSTEM);
            let icon = if far(&path) { String::new() } else { path.clone() };
            let opens = if path.starts_with("::") { format!("shell:{path}") } else { path };
            out.push(Entry { name, opens, folder: is(SFGAO_FOLDER) && !is(SFGAO_STREAM), icon });
        }
    }
    if files || !out.iter().any(|e| e.opens.ends_with(":\\")) {
        out.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| unsafe { StrCmpLogicalW(&HSTRING::from(&a.name), &HSTRING::from(&b.name)) }.cmp(&0)));
    }
    share_pictures(&mut out);
    Ok(out)
}
/// Most files look like others of their kind, and most folders like any other: one picture will do for all of them.
fn share_pictures(v: &mut [Entry]) {
    let mut kinds: HashMap<String, String> = HashMap::new();
    for e in v.iter_mut().filter(|e| e.icon.contains(":\\") && !e.icon.ends_with(":\\")) {
        let kind = if e.folder {
            // Windows marks folders with a look of their own this way.
            let own = std::fs::metadata(&e.icon).is_ok_and(|m| m.file_attributes() & (FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0);
            if own {
                continue;
            } else {
                "\\".into()
            }
        } else {
            let ext = Path::new(&e.icon).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ["exe", "lnk", "url", "ico", "cur", "ani", "appref-ms", "msc", "scr"].contains(&ext.as_str()) {
                continue;
            }
            // Pictures would show themselves; in a small list their kind says more.
            ext
        };
        e.icon = kinds.entry(kind).or_insert_with(|| e.icon.clone()).clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    #[test]
    fn folders_come_first_and_numbers_count() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("smooth-folders-{}", std::process::id()));
        for d in ["b", "a"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for f in ["10.txt", "9.txt", "z.zip"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let v = list(&dir.to_string_lossy());
        let none = list(&dir.join("a").to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            v.iter().map(|e| (Path::new(&e.opens).file_name().unwrap().to_str().unwrap(), e.folder)).collect::<Vec<_>>(),
            [("a", true), ("b", true), ("9.txt", false), ("10.txt", false), ("z.zip", false)]
        );
        assert_eq!((&v[0].icon, &v[2].icon), (&v[1].icon, &v[3].icon), "one picture for all of a kind");
        assert!(none.is_empty() && list(r"C:\there is no such folder").is_empty());
    }
    #[test]
    fn places_that_are_no_folders_on_a_disk() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert!(list("shell:ControlPanelFolder").iter().any(|e| e.opens.starts_with("shell:::{")));
    }
}
