//! The jump lists of apps: read, and opened.
use crate::util::{reg_u32, take, text};
use smooth_core::jump::{self, Group, Item, Kind, Opens};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// As many as Windows 7 had.
const MAX: u32 = 10;
const LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const NETWORK: u32 = 4;

const fn package(pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid }
}
const MODERN: PROPERTYKEY = package(14);
const CONTEXT: PROPERTYKEY = package(20);

fn file(id: &str, folder: &str, end: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Recent").join(folder);
    Some(dir.join(format!("{}.{end}", jump::file_name(id))))
}

/// The jump list of an app. Documents are left out unless `documents`. Slow: runs on a worker thread.
pub fn list(id: &str, documents: bool) -> Vec<Group> {
    if id.starts_with("steam:") {
        return vec![];
    }
    let own = file(id, "CustomDestinations", "customDestinations-ms").and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
    let mut v: Vec<Group> = jump::groups(&own, link).into_iter().map(|(kind, items)| Group { kind: named(kind), items: items.into_iter().flatten().collect() }).collect();
    if v.is_empty() {
        // An app that says nothing gets what was used last.
        v.push(Group { kind: Kind::Recent, items: vec![] });
    }
    // The user can turn this off in the settings of Windows.
    let tracked = reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackDocs") != Some(0);
    for g in &mut v {
        match g.kind {
            Kind::Recent if documents && tracked => g.items = used(id, ADLT_RECENT).unwrap_or_default(),
            Kind::Frequent if documents && tracked => g.items = used(id, ADLT_FREQUENT).unwrap_or_default(),
            _ => {}
        }
    }
    v.push(Group { kind: Kind::Pinned, items: pinned(id).unwrap_or_default() });
    jump::tidy(v)
}

/// Apps may give a place in their files instead of a name.
fn plain(name: String) -> String {
    if !name.starts_with('@') {
        return name;
    }
    let mut b = [0u16; 512];
    unsafe { SHLoadIndirectString(&HSTRING::from(&name), &mut b, None) }.map_or(String::new(), |_| text(&b))
}
fn named(k: Kind) -> Kind {
    match k {
        Kind::Named(n) => Kind::Named(plain(n)),
        k => k,
    }
}

fn used(id: &str, kind: APPDOCLISTTYPE) -> Result<Vec<Item>> {
    unsafe {
        let l: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
        l.SetAppID(&HSTRING::from(id))?;
        all(&l.GetList(kind, MAX)?)
    }
}
fn all(v: &IObjectArray) -> Result<Vec<Item>> {
    unsafe {
        let mut out = vec![];
        for i in 0..v.GetCount()? {
            if let Ok(s) = v.GetAt::<IShellItem>(i) {
                out.extend(s.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok().and_then(|p| document(&take(p))));
            } else if let Ok(l) = v.GetAt::<IShellLinkW>(i) {
                out.extend(keep(&l).ok().and_then(|b| link(&b)).and_then(|(i, _)| i));
            }
        }
        Ok(out)
    }
}

/// What the taskbar of Windows itself uses to pin. No documentation promises it, so every version of it is asked for by its own
/// id, and without one nothing can be pinned. The first version is the only one whose `GetList` takes no flags.
#[allow(non_snake_case)]
mod inner {
    use super::*;
    use std::ffi::c_void;
    pub const AUTOMATIC: GUID = GUID::from_u128(0xF0AE1542_F497_484B_A175_A20DB09144BA);
    pub const OWN: GUID = GUID::from_u128(0x77F10CF0_3DB5_4966_B520_B7C54FD35ED6);
    #[interface("bc10dce3-62f2-4bc6-af37-db46ed7873c4")]
    pub unsafe trait IAutomatic: IUnknown {
        pub fn Initialize(&self, id: PCWSTR, link: PCWSTR, more: PCWSTR) -> HRESULT;
        pub fn HasList(&self, has: *mut BOOL) -> HRESULT;
        pub fn GetList(&self, kind: i32, max: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
        pub fn AddUsagePoint(&self) -> HRESULT;
        pub fn PinItem(&self, item: *mut c_void, at: i32) -> HRESULT;
    }
    #[interface("e9c5ef8d-fd41-4f72-ba87-eb03bad5817c")]
    pub unsafe trait IAutomatic2: IUnknown {
        pub fn Initialize(&self, id: PCWSTR, link: PCWSTR, more: PCWSTR) -> HRESULT;
        pub fn HasList(&self, has: *mut BOOL) -> HRESULT;
        pub fn GetList(&self, kind: i32, max: u32, flags: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
        pub fn AddUsagePoint(&self) -> HRESULT;
        pub fn PinItem(&self, item: *mut c_void, at: i32) -> HRESULT;
    }
    // The lists apps write; only its beginning.
    #[interface("febd543d-1f7b-4b38-940b-5933bd2cb21b")]
    pub unsafe trait IOwn: IUnknown {
        pub fn SetMinItems(&self) -> HRESULT;
        pub fn SetApplicationID(&self, id: PCWSTR) -> HRESULT;
        pub fn GetSlotCount(&self) -> HRESULT;
        pub fn GetCategoryCount(&self, n: *mut u32) -> HRESULT;
        pub fn GetCategory(&self) -> HRESULT;
        pub fn DeleteCategory(&self) -> HRESULT;
        pub fn EnumerateCategoryDestinations(&self) -> HRESULT;
        pub fn RemoveDestination(&self, item: *mut c_void) -> HRESULT;
    }
    #[interface("507101cd-f6ad-46c8-8e20-eeb9e6bac47f")]
    pub unsafe trait IOwn2: IUnknown {
        pub fn SetMinItems(&self) -> HRESULT;
        pub fn SetApplicationID(&self, id: PCWSTR) -> HRESULT;
        pub fn GetSlotCount(&self) -> HRESULT;
        pub fn GetCategoryCount(&self, n: *mut u32) -> HRESULT;
        pub fn GetCategory(&self) -> HRESULT;
        pub fn DeleteCategory(&self) -> HRESULT;
        pub fn EnumerateCategoryDestinations(&self) -> HRESULT;
        pub fn RemoveDestination(&self, item: *mut c_void) -> HRESULT;
    }

    pub enum Automatic {
        First(IAutomatic),
        Second(IAutomatic2),
    }
    impl Automatic {
        pub fn of(id: &str) -> Result<Automatic> {
            unsafe {
                let u: IUnknown = CoCreateInstance(&AUTOMATIC, None, CLSCTX_INPROC_SERVER)?;
                let (id, no) = (HSTRING::from(id), PCWSTR::null());
                if let Ok(a) = u.cast::<IAutomatic>() {
                    a.Initialize(PCWSTR(id.as_ptr()), no, no).ok()?;
                    return Ok(Automatic::First(a));
                }
                let a: IAutomatic2 = u.cast()?;
                a.Initialize(PCWSTR(id.as_ptr()), no, no).ok()?;
                Ok(Automatic::Second(a))
            }
        }
        pub fn pinned(&self) -> Result<IObjectArray> {
            let mut p = std::ptr::null_mut();
            unsafe {
                match self {
                    Automatic::First(a) => a.GetList(0, 50, &IObjectArray::IID, &mut p),
                    Automatic::Second(a) => a.GetList(0, 50, 1, &IObjectArray::IID, &mut p),
                }
                .and_then(|| Type::from_abi(p))
            }
        }
        pub fn pin(&self, item: &IUnknown, on: bool) -> Result<()> {
            let at = if on { -1 } else { -2 };
            unsafe {
                match self {
                    Automatic::First(a) => a.PinItem(item.as_raw(), at),
                    Automatic::Second(a) => a.PinItem(item.as_raw(), at),
                }
                .ok()
            }
        }
    }
    /// Take something out of a group the app made.
    pub fn drop_own(id: &str, item: &IUnknown) -> Result<()> {
        unsafe {
            let u: IUnknown = CoCreateInstance(&OWN, None, CLSCTX_INPROC_SERVER)?;
            let id = HSTRING::from(id);
            if let Ok(o) = u.cast::<IOwn>() {
                o.SetApplicationID(PCWSTR(id.as_ptr())).ok()?;
                return o.RemoveDestination(item.as_raw()).ok();
            }
            let o: IOwn2 = u.cast()?;
            o.SetApplicationID(PCWSTR(id.as_ptr())).ok()?;
            o.RemoveDestination(item.as_raw()).ok()
        }
    }
}

static CAN_PIN: AtomicBool = AtomicBool::new(false);
/// Whether this Windows lets us pin. Known once a list was read.
pub fn can_pin() -> bool {
    CAN_PIN.load(Relaxed)
}

/// The object Windows knows an item by.
fn object(item: &Opens) -> Result<IUnknown> {
    match item {
        Opens::File(p) => unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None)?.cast() },
        Opens::Link(b) => load(b).ok_or(E_INVALIDARG)?.0.cast(),
    }
}
/// Pin an item to the jump list of `id`, or take the pin away. Slow: runs on a worker thread.
pub fn pin(id: &str, item: &Opens, on: bool) -> Result<()> {
    inner::Automatic::of(id)?.pin(&object(item)?, on)
}
/// Take an item off the jump list of `id`: a used document, or something from a group the app made.
pub fn remove(id: &str, item: &Opens, own: bool) -> Result<()> {
    let object = object(item)?;
    if own {
        return inner::drop_own(id, &object);
    }
    unsafe {
        let d: IApplicationDestinations = CoCreateInstance(&ApplicationDestinations, None, CLSCTX_INPROC_SERVER)?;
        d.SetAppID(&HSTRING::from(id))?;
        d.RemoveDestination(&object)
    }
}

/// Files that are not here right now: on another computer, or on a drive that may have to wake up.
pub(crate) fn far(path: &str) -> bool {
    path.starts_with("\\\\") || path.get(..3).is_some_and(|root| root.ends_with(":\\") && unsafe { GetDriveTypeW(&HSTRING::from(root)) } == NETWORK)
}
fn document(path: &str) -> Option<Item> {
    let path = match path.strip_prefix("knownfolder:").and_then(|k| k.trim_matches(['{', '}']).try_into().ok()) {
        Some(k) => take(unsafe { SHGetKnownFolderPath(&k, KF_FLAG_DEFAULT, None) }.ok()?),
        None => path.to_string(),
    };
    let real = path.contains(":\\") || path.starts_with("\\\\");
    let far = far(&path);
    // What is gone cannot be opened; what is far away is not woken up just to be listed.
    if real && !far && !Path::new(&path).exists() {
        return None;
    }
    let name = if real {
        Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned())
    } else {
        // Such as "This PC".
        unsafe { take(SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(&path), None).ok()?.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?) }
    };
    Some(Item { name, key: String::new(), icon: if far { String::new() } else { path.clone() }, opens: Opens::File(path) })
}

fn pinned(id: &str) -> Option<Vec<Item>> {
    let list = inner::Automatic::of(id);
    CAN_PIN.store(list.is_ok(), Relaxed);
    let f = file(id, "AutomaticDestinations", "automaticDestinations-ms").filter(|f| f.exists())?;
    if let Ok(v) = list.and_then(|l| all(&l.pinned()?)) {
        return Some(v);
    }
    // Without the inner ways, documents at least can be read from the file.
    unsafe {
        let s = StgOpenStorage(&HSTRING::from(f.as_os_str()), None, STGM_READ | STGM_SHARE_DENY_WRITE, None, 0).ok()?;
        let s = s.OpenStream(w!("DestList"), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0).ok()?;
        let mut stat = STATSTG::default();
        s.Stat(&mut stat, STATFLAG_NONAME).ok()?;
        let mut b = vec![0u8; stat.cbSize.min(4 << 20) as usize];
        let mut n = 0;
        s.Read(b.as_mut_ptr().cast(), b.len() as u32, Some(&mut n)).ok().ok()?;
        b.truncate(n as usize);
        Some(jump::pins(&b).iter().filter_map(|p| document(p)).collect())
    }
}

/// A shortcut from its bytes, and how many of them it took. Nothing but shortcuts is brought to life from such a file.
fn load(b: &[u8]) -> Option<(IShellLinkW, usize)> {
    let body = b.strip_prefix(&LINK)?;
    unsafe {
        let s = SHCreateMemStream(Some(body))?;
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut at = 0;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut at)).ok()?;
        Some((l, LINK.len() + at as usize))
    }
}
fn keep(l: &IShellLinkW) -> Result<Vec<u8>> {
    unsafe {
        let s = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
        l.cast::<IPersistStream>()?.Save(&s, false)?;
        let mut len = 0;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut len))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut b = vec![0u8; len as usize];
        s.Read(b.as_mut_ptr().cast(), b.len() as u32, None).ok()?;
        Ok([&LINK[..], &b].concat())
    }
}
fn prop(l: &IShellLinkW, k: &PROPERTYKEY) -> String {
    unsafe { l.cast::<IPropertyStore>().and_then(|s| s.GetValue(k)).map(|v| v.to_string()).unwrap_or_default() }
}
fn path(l: &IShellLinkW) -> String {
    let mut b = [0u16; 1024];
    unsafe { l.GetPath(&mut b, std::ptr::null_mut(), 0) }.map_or(String::new(), |_| text(&b))
}

/// `None` inside is a line between tasks, which is not shown.
fn link(b: &[u8]) -> Option<(Option<Item>, usize)> {
    let (l, len) = load(b)?;
    // The property is there only when it is set, whatever the bindings make of its value.
    let line = unsafe { l.cast::<IPropertyStore>().and_then(|s| s.GetValue(&PKEY_AppUserModel_IsDestListSeparator)) }.is_ok_and(|v| bool::try_from(&v).unwrap_or(false));
    if line {
        return Some((None, len));
    }
    let target = path(&l);
    let mut args = vec![0u16; 32_768];
    let args = unsafe { l.GetArguments(&mut args) }.map_or(String::new(), |_| text(&args));
    let key = if target.is_empty() { String::new() } else { format!("{}\n{args}", target.to_lowercase()) };
    let mut name = plain(prop(&l, &PKEY_Title));
    if name.is_empty() {
        let mut b = [0u16; 1024];
        name = unsafe { l.GetDescription(&mut b) }.map_or(String::new(), |_| plain(text(&b)));
    }
    if name.is_empty() {
        name = crate::util::file_stem(&target);
    }
    let (mut at, mut index) = ([0u16; 1024], 0);
    let at = unsafe { l.GetIconLocation(&mut at, &mut index) }.map_or(String::new(), |_| text(&at));
    let icon = match (at.is_empty(), far(&at) || far(&target)) {
        (_, true) => String::new(),
        (true, _) => target,
        _ => format!("{}{index}|{at}", crate::apps::IN_FILE),
    };
    Some(((!name.is_empty()).then(|| Item { name, key, icon, opens: Opens::Link(b[..len].to_vec()) }), len))
}

/// Open an item of the jump list of `id`. Slow: runs on a worker thread.
pub fn open(id: &str, item: &Opens) -> bool {
    let (id, item) = (id.to_string(), item.clone());
    // Shell objects of other programs want a thread of their own.
    let own = std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = match &item {
            Opens::File(p) => with(&id, p).is_ok_and(|x| x) || crate::util::open(&if p.starts_with("::") { format!("shell:{p}") } else { p.clone() }),
            Opens::Link(b) => load(b).is_some_and(|(l, _)| start(&l)),
        };
        if done {
            // Leaving at once would take the request along.
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        CoUninitialize();
        done
    });
    own.join().unwrap_or(false)
}

/// Open a document with the app whose list it is in, which need not be the usual one for such files.
fn with(id: &str, path: &str) -> Result<bool> {
    let p = Path::new(path);
    let Some(ext) = p.extension().filter(|_| !p.is_dir()) else { return Ok(false) };
    let target = crate::apps::target(id).to_lowercase();
    unsafe {
        let all = SHAssocEnumHandlers(&HSTRING::from(format!(".{}", ext.to_string_lossy())), ASSOC_FILTER_NONE)?;
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return Ok(false);
            }
            let Some(h) = one[0].take() else { continue };
            let known = h.cast::<IObjectWithAppUserModelID>().and_then(|o| o.GetAppID()).map(take).is_ok_and(|a| a.eq_ignore_ascii_case(id));
            if known || !target.is_empty() && h.GetName().map(take).is_ok_and(|n| n.to_lowercase() == target) {
                let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
                let data: IDataObject = i.BindToHandler(None, &BHID_DataObject)?;
                return h.Invoke(&data).map(|_| true);
            }
        }
    }
}

fn start(l: &IShellLinkW) -> bool {
    unsafe {
        // Apps of the Store are not started by their file.
        let app = prop(l, &PKEY_AppUserModel_ID);
        if app.contains('!') {
            let modern = SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(format!("shell:AppsFolder\\{app}")), None).and_then(|i| i.GetUInt32(&MODERN)).unwrap_or(0) != 0;
            if modern {
                let go = || -> Result<u32> {
                    let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)?;
                    m.ActivateApplication(&HSTRING::from(&app), &HSTRING::from(prop(l, &CONTEXT)), AO_NONE)
                };
                return go().is_ok();
            }
        }
        let (mut args, mut dir) = (vec![0u16; 32_768], [0u16; 1024]);
        let _ = l.GetArguments(&mut args);
        let _ = l.GetWorkingDirectory(&mut dir);
        let (path, args, dir) = (HSTRING::from(path(l)), HSTRING::from(text(&args)), HSTRING::from(text(&dir)));
        let admin = l.cast::<IShellLinkDataList>().and_then(|d| d.GetFlags()).is_ok_and(|f| f & SLDF_RUNAS_USER.0 as u32 != 0);
        let mut x = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            lpVerb: if admin { w!("runas") } else { PCWSTR::null() },
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(dir.as_ptr()),
            nShow: l.GetShowCmd().unwrap_or(SW_SHOWNORMAL).0,
            ..Default::default()
        };
        if !path.is_empty() {
            x.lpFile = PCWSTR(path.as_ptr());
            return ShellExecuteExW(&mut x).is_ok();
        }
        // A place that is no file.
        let Ok(list) = l.GetIDList() else { return false };
        x.fMask = SEE_MASK_IDLIST;
        x.lpIDList = list.cast();
        let done = ShellExecuteExW(&mut x).is_ok();
        CoTaskMemFree(Some(list as *const _));
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;
    #[test]
    fn a_task_survives_being_kept() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let exe = format!(r"{}\System32\cmd.exe", std::env::var("SystemRoot").unwrap());
        let mut b = unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(&HSTRING::from(&exe)).unwrap();
            l.SetArguments(w!("/k ver")).unwrap();
            l.SetDescription(w!("Say the version")).unwrap();
            l.SetIconLocation(w!(r"C:\Windows\explorer.exe"), 3).unwrap();
            keep(&l).unwrap()
        };
        let len = b.len();
        // What follows belongs to the next one.
        b.extend([7; 40]);
        let (item, used) = link(&b).unwrap();
        let item = item.unwrap();
        assert_eq!((used, item.name.as_str(), item.icon.as_str()), (len, "Say the version", r"in:3|C:\Windows\explorer.exe"));
        let Opens::Link(kept) = item.opens else { panic!("a shortcut") };
        assert_eq!(path(&load(&kept).unwrap().0).to_lowercase(), exe.to_lowercase());
        // Anything else is refused by its first bytes.
        b[0] = 2;
        assert!(link(&b).is_none());
    }
    #[test]
    fn a_kept_task_starts_with_its_arguments_in_its_folder() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("smooth-jump-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(&HSTRING::from(format!(r"{}\System32\cmd.exe", std::env::var("SystemRoot").unwrap()))).unwrap();
            l.SetArguments(w!("/c echo done> ran.txt")).unwrap();
            l.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).unwrap();
            l.SetShowCmd(SW_SHOWMINNOACTIVE).unwrap();
            keep(&l).unwrap()
        };
        assert!(start(&load(&kept).unwrap().0));
        let ran = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::read_to_string(dir.join("ran.txt")).is_ok_and(|t| t.trim() == "done")
        });
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ran);
    }
    /// Uses the real folder of jump lists, under the name of an app that does not exist.
    #[test]
    #[ignore = "writes to the jump lists of the user, and cleans up after itself"]
    fn pinned_unpinned_and_removed() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let id = format!("Smooth.Test.{}", std::process::id());
        let dir = PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(&id);
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("smooth-one.txt");
        std::fs::write(&doc, "x").unwrap();
        let app = HSTRING::from(&id);
        let own = || -> Result<ICustomDestinationList> {
            unsafe {
                let l: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
                l.SetAppID(&app)?;
                Ok(l)
            }
        };
        let write = || -> Result<()> {
            unsafe {
                let l = own()?;
                let mut slots = 0;
                let _: IObjectArray = l.BeginList(&mut slots)?;
                let sites: Common::IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
                for name in ["a", "b"] {
                    let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    s.SetPath(&HSTRING::from(std::env::current_exe().unwrap().as_os_str()))?;
                    s.SetArguments(&HSTRING::from(name))?;
                    let p: IPropertyStore = s.cast()?;
                    p.SetValue(&PKEY_Title, &PROPVARIANT::from(name))?;
                    p.Commit()?;
                    sites.AddObject(&s)?;
                }
                l.AppendCategory(w!("Sites"), &sites)?;
                l.CommitList()
            }
        };
        let see = |want: &[(&str, &[&str])]| {
            let got: Vec<(String, Vec<String>)> =
                list(&id, true).into_iter().map(|g| (if let Kind::Named(n) = g.kind { n } else { format!("{:?}", g.kind) }, g.items.into_iter().map(|i| i.name).collect())).collect();
            let same = got.len() == want.len() && got.iter().zip(want).all(|(a, b)| a.0 == b.0 && a.1 == b.1);
            if same {
                Ok(())
            } else {
                Err(format!("{got:?} instead of {want:?}"))
            }
        };
        let run = || -> std::result::Result<(), String> {
            let said = |what: &str| {
                let what = what.to_string();
                move |e: Error| format!("{what}: {e}")
            };
            let file = Opens::File(doc.to_string_lossy().into_owned());
            pin(&id, &file, true).map_err(said("pin"))?;
            see(&[("Pinned", &["smooth-one.txt"])])?;
            pin(&id, &file, false).map_err(said("unpin"))?;
            see(&[])?;
            write().map_err(said("write"))?;
            see(&[("Sites", &["a", "b"])])?;
            let site = |n: usize| list(&id, true).last().unwrap().items[n].opens.clone();
            let (a, b) = (site(0), site(1));
            pin(&id, &b, true).map_err(said("pin a shortcut"))?;
            see(&[("Pinned", &["b"]), ("Sites", &["a"])])?;
            remove(&id, &a, true).map_err(said("remove"))?;
            see(&[("Pinned", &["b"])])?;
            pin(&id, &b, false).map_err(said("unpin a shortcut"))?;
            see(&[("Sites", &["b"])])
        };
        let r = run();
        let _ = own().and_then(|l| unsafe { l.DeleteList(&app) });
        for (folder, end) in [("AutomaticDestinations", "automaticDestinations-ms"), ("CustomDestinations", "customDestinations-ms")] {
            let _ = std::fs::remove_file(file(&id, folder, end).unwrap());
        }
        let _ = std::fs::remove_dir_all(&dir);
        r.unwrap();
    }
    #[test]
    fn a_missing_document_is_left_out() {
        assert!(document(r"C:\there is no such file.txt").is_none());
        let exe = std::env::current_exe().unwrap();
        assert_eq!(document(&exe.to_string_lossy()).unwrap().name, exe.file_name().unwrap().to_string_lossy());
    }
}
