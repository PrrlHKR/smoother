//! Jump lists: what an app offers beside its name in Start. Windows keeps them in two files for every app, one written by
//! Windows (used documents) and one by the app (its own groups and tasks).

/// What kind of a group it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Pinned,
    Frequent,
    Recent,
    Tasks,
    /// Named by the app.
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Opens {
    /// A document or folder, opened with the app it is listed for.
    File(String),
    /// A shortcut the way Windows stores it.
    Link(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    /// What tells a shortcut from others: its target and arguments. Empty for documents.
    pub key: String,
    /// The key of its picture; empty for that of the app.
    pub icon: String,
    pub opens: Opens,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: Kind,
    pub items: Vec<Item>,
}

/// The name Windows gives the files of an app, without the ending: CRC-64 of the app's id in capitals.
pub fn file_name(id: &str) -> String {
    let mut h = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        h ^= b as u64;
        for _ in 0..8 {
            h = if h & 1 == 1 { h >> 1 ^ 0x92C6_4265_D321_39A4 } else { h >> 1 };
        }
    }
    format!("{h:x}")
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}
fn wide(b: &[u8], at: usize, letters: usize) -> Option<String> {
    let b = b.get(at..at.checked_add(letters * 2)?)?;
    Some(String::from_utf16_lossy(&b.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
}

/// The documents pinned to an app, in the user's order, from the `DestList` stream of the file Windows writes.
pub fn pins(b: &[u8]) -> Vec<String> {
    let mut out = vec![];
    // The first version had shorter entries.
    let (size, after) = if u32_at(b, 0) == Some(1) { (112, 0) } else { (128, 4) };
    let mut at = 32;
    while let (Some(place), Some(letters)) = (u32_at(b, at + 108), u16_at(b, at + size)) {
        let Some(path) = wide(b, at + size + 2, letters) else { break };
        if place != u32::MAX {
            out.push((place, path));
        }
        at += size + 2 + letters * 2 + after;
    }
    out.sort_by_key(|p| p.0);
    out.into_iter().map(|p| p.1).collect()
}

const END: [u8; 4] = 0xBABF_FBABu32.to_le_bytes();

/// The groups of the file an app writes. `read` is given the bytes from the beginning of an item, and says what it is and how
/// long, or `None` if it cannot; then the rest of that group is left out.
pub fn groups<T>(b: &[u8], mut read: impl FnMut(&[u8]) -> Option<(T, usize)>) -> Vec<(Kind, Vec<T>)> {
    let mut out = vec![];
    if u32_at(b, 0) != Some(2) {
        return out;
    }
    let mut at = 12;
    for _ in 0..u32_at(b, 4).unwrap_or(0) {
        let Some(kind) = u32_at(b, at) else { break };
        at += 4;
        let (kind, count) = match kind {
            0 => {
                let Some(letters) = u16_at(b, at) else { break };
                let Some(name) = wide(b, at + 2, letters) else { break };
                at += 2 + letters * 2 + 4;
                (Some(Kind::Named(name)), u32_at(b, at - 4))
            }
            1 => {
                at += 4;
                let kind = match u32_at(b, at - 4) {
                    Some(1) => Some(Kind::Frequent),
                    Some(2) => Some(Kind::Recent),
                    _ => None,
                };
                (kind, Some(0))
            }
            2 => {
                at += 4;
                (Some(Kind::Tasks), u32_at(b, at - 4))
            }
            _ => break,
        };
        let mut items = vec![];
        for _ in 0..count.unwrap_or(0) {
            let Some((item, len)) = b.get(at..).filter(|b| !b.is_empty()).and_then(&mut read) else { break };
            items.push(item);
            at += len;
        }
        if let Some(kind) = kind {
            out.push((kind, items));
        }
        // Every group ends with the same mark.
        let Some(end) = b.get(at..).and_then(|b| b.windows(4).position(|w| w == END)) else { break };
        at += end + 4;
    }
    out
}

/// Put a list together: what is pinned comes first and only once, tasks come last, and empty groups are left out.
pub fn tidy(mut v: Vec<Group>) -> Vec<Group> {
    v.sort_by_key(|g| match g.kind {
        Kind::Pinned => 0,
        Kind::Tasks => 2,
        _ => 1,
    });
    let (mut seen, mut links): (Vec<String>, Vec<String>) = (vec![], vec![]);
    for g in &mut v {
        g.items.retain(|i| match &i.opens {
            Opens::File(p) => {
                let p = p.to_lowercase();
                let new = !seen.contains(&p);
                if new {
                    seen.push(p);
                }
                new
            }
            // The app may well list something twice itself.
            Opens::Link(_) if g.kind == Kind::Pinned => {
                links.push(i.key.clone());
                true
            }
            Opens::Link(_) => i.key.is_empty() || g.kind == Kind::Tasks || !links.contains(&i.key),
        });
    }
    v.retain(|g| !g.items.is_empty());
    v
}

/// How many items of each group fit into `room` lines, when a heading takes one as well. Pinned ones and tasks go first; the
/// others share what is left, from the top.
pub fn fit(v: &[Group], room: usize) -> Vec<usize> {
    let mut left = room;
    let mut out = vec![0; v.len()];
    let first = |g: &Group| matches!(g.kind, Kind::Pinned | Kind::Tasks);
    for turn in [true, false] {
        for (g, n) in v.iter().zip(&mut out).filter(|(g, _)| first(g) == turn) {
            *n = g.items.len().min(left.saturating_sub(1));
            if *n > 0 {
                left -= *n + 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_known_apps() {
        // From published lists of such files.
        assert_eq!(file_name("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        assert_eq!(file_name("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\notepad.exe"), "9b9cdc69c1c24e2b");
        assert_eq!(file_name("Chrome"), "5d696d521de238c3");
    }

    fn dest(version: u32, v: &[(&str, i32)]) -> Vec<u8> {
        let mut b = version.to_le_bytes().to_vec();
        b.resize(32, 0);
        for (path, pin) in v {
            let from = b.len();
            b.resize(from + 108, 7);
            b.extend(pin.to_le_bytes());
            b.resize(from + if version == 1 { 112 } else { 128 }, 7);
            b.extend((path.encode_utf16().count() as u16).to_le_bytes());
            b.extend(path.encode_utf16().flat_map(u16::to_le_bytes));
            b.resize(b.len() + if version == 1 { 0 } else { 4 }, 0);
        }
        b
    }
    #[test]
    fn pinned_documents_in_their_order() {
        for version in [1, 4, 6] {
            let b = dest(version, &[(r"C:\b.txt", 1), (r"C:\no.txt", -1), (r"C:\ą.txt", 0)]);
            assert_eq!(pins(&b), [r"C:\ą.txt", r"C:\b.txt"], "version {version}");
            for n in 0..b.len() {
                pins(&b[..n]);
            }
        }
    }

    #[test]
    fn groups_of_an_app() {
        let mut b = [2u32, 4, 0].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let num = |b: &mut Vec<u8>, n: u32| b.extend(n.to_le_bytes());
        num(&mut b, 0);
        b.extend(2u16.to_le_bytes());
        b.extend("Hi".encode_utf16().flat_map(u16::to_le_bytes));
        num(&mut b, 2);
        b.extend([1, 2]);
        b.extend(END);
        num(&mut b, 1);
        num(&mut b, 2);
        b.extend(END);
        // An item that cannot be read ends its group, not the list.
        num(&mut b, 0);
        b.extend(0u16.to_le_bytes());
        num(&mut b, 3);
        b.extend([3, 99, 4]);
        b.extend(END);
        num(&mut b, 2);
        num(&mut b, 1);
        b.extend([5]);
        b.extend(END);
        let read = |b: &[u8]| (b[0] != 99).then_some((b[0], 1));
        assert_eq!(groups(&b, read), [(Kind::Named("Hi".into()), vec![1, 2]), (Kind::Recent, vec![]), (Kind::Named("".into()), vec![3]), (Kind::Tasks, vec![5])]);
        for n in 0..b.len() {
            groups(&b[..n], read);
        }
        b[0] = 9;
        assert!(groups(&b, read).is_empty());
    }

    fn group(kind: Kind, names: &[&str]) -> Group {
        Group { kind, items: names.iter().map(|n| Item { name: n.to_string(), key: String::new(), icon: String::new(), opens: Opens::File(n.to_string()) }).collect() }
    }
    #[test]
    fn pinned_first_tasks_last_and_nothing_twice() {
        let v = tidy(vec![group(Kind::Tasks, &["t"]), group(Kind::Recent, &["a", "B"]), group(Kind::Frequent, &["b", "a"]), group(Kind::Pinned, &["b"])]);
        let names: Vec<_> = v.iter().map(|g| g.items.iter().map(|i| i.name.as_str()).collect::<String>()).collect();
        assert_eq!(names, ["b", "a", "t"]);
    }
    #[test]
    fn a_pinned_shortcut_is_not_shown_again() {
        let link = |key: &str| Item { name: "x".into(), key: key.into(), icon: String::new(), opens: Opens::Link(vec![]) };
        let g = |kind, keys: &[&str]| Group { kind, items: keys.iter().map(|k| link(k)).collect() };
        let v = tidy(vec![g(Kind::Named("Sites".into()), &["a", "b", "b", ""]), g(Kind::Tasks, &["a"]), g(Kind::Pinned, &["a", ""])]);
        assert_eq!(v.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [2, 3, 1]);
    }
    #[test]
    fn pinned_and_tasks_keep_their_place() {
        let v = [group(Kind::Pinned, &["1", "2"]), group(Kind::Recent, &["3", "4", "5", "6"]), group(Kind::Tasks, &["7"])];
        assert_eq!(fit(&v, 20), [2, 4, 1]);
        assert_eq!(fit(&v, 8), [2, 2, 1]);
        // A heading alone says nothing.
        assert_eq!(fit(&v, 6), [2, 0, 1]);
        assert_eq!(fit(&v, 0), [0, 0, 0]);
    }
}
