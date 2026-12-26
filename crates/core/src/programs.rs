//! The folders of the Start menu: the user's own and everyone's, laid over each other as one tree.
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub name: String,
    pub folders: Vec<Folder>,
    /// Name, and what it opens.
    pub items: Vec<(String, String)>,
}

/// One line of the tree, the way it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Row<'a> {
    pub depth: usize,
    pub name: &'a str,
    /// What it opens; `None` for a folder.
    pub opens: Option<&'a str>,
    /// For a folder: what it is known by, and whether its contents follow.
    pub key: String,
    pub open: bool,
}

impl Folder {
    /// From places such as `Tools\\Paint` and what they open. Of two with the same place the first counts.
    pub fn build(list: impl IntoIterator<Item = (String, String)>) -> Folder {
        let mut root = Folder::default();
        for (place, opens) in list {
            let mut parts: Vec<&str> = place.split('\\').filter(|p| !p.is_empty()).collect();
            let Some(name) = parts.pop() else { continue };
            let mut at = &mut root;
            for p in parts {
                let i = at.folders.iter().position(|f| same(&f.name, p)).unwrap_or_else(|| {
                    at.folders.push(Folder { name: p.into(), ..Default::default() });
                    at.folders.len() - 1
                });
                at = &mut at.folders[i];
            }
            if !at.items.iter().any(|i| same(&i.0, name)) {
                at.items.push((name.into(), opens));
            }
        }
        root.sort();
        root
    }
    fn sort(&mut self) {
        self.items.sort_by_cached_key(|i| i.0.to_lowercase());
        self.folders.sort_by_cached_key(|f| f.name.to_lowercase());
        self.folders.iter_mut().for_each(Folder::sort);
    }
    /// The folder known by a key, as in [`Row::key`]; empty for the outermost.
    pub fn at(&self, key: &str) -> Option<&Folder> {
        key.split('\\').filter(|p| !p.is_empty()).try_fold(self, |f, p| f.folders.iter().find(|x| same(&x.name, p)))
    }
    /// The lines to show when these folders are open: programs first, then folders, as Windows 7 had them.
    pub fn rows(&self, open: &HashSet<String>) -> Vec<Row<'_>> {
        let mut out = vec![];
        self.add(open, 0, "", &mut out);
        out
    }
    fn add<'a>(&'a self, open: &HashSet<String>, depth: usize, above: &str, out: &mut Vec<Row<'a>>) {
        out.extend(self.items.iter().map(|(name, opens)| Row { depth, name, opens: Some(opens), key: String::new(), open: false }));
        for f in &self.folders {
            let key = format!("{above}\\{}", f.name.to_lowercase());
            let on = open.contains(&key);
            out.push(Row { depth, name: &f.name, opens: None, key: key.clone(), open: on });
            if on {
                f.add(open, depth + 1, &key, out);
            }
        }
    }
}
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_key_leads_to_its_folder() {
        let t = tree();
        assert_eq!(t.at(""), Some(&t));
        assert_eq!(t.at("\\tools\\deep").map(|f| f.items[0].0.as_str()), Some("Probe"));
        assert_eq!(t.at("\\tools\\none"), None);
    }
    fn tree() -> Folder {
        let v = [("Tools\\Paint", "1"), ("notepad", "2"), ("TOOLS\\Deep\\Probe", "3"), ("Zed", "4"), ("Tools\\paint", "5"), ("Extras\\Map", "6"), ("", "7")];
        Folder::build(v.map(|(a, b)| (a.to_string(), b.to_string())))
    }
    #[test]
    fn two_menus_become_one() {
        let t = tree();
        assert_eq!(t.items, [("notepad".into(), "2".into()), ("Zed".into(), "4".into())]);
        assert_eq!(t.folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Extras", "Tools"]);
        assert_eq!(t.folders[1].items, [("Paint".into(), "1".into())], "the first one counts");
    }
    #[test]
    fn folders_open_in_place() {
        let t = tree();
        let names = |open: &[&str]| t.rows(&open.iter().map(|s| s.to_string()).collect()).iter().map(|r| format!("{}{}", r.depth, r.name)).collect::<Vec<_>>();
        assert_eq!(names(&[]), ["0notepad", "0Zed", "0Extras", "0Tools"]);
        assert_eq!(names(&["\\tools"]), ["0notepad", "0Zed", "0Extras", "0Tools", "1Paint", "1Deep"]);
        assert_eq!(names(&["\\tools", "\\tools\\deep"]).last().unwrap(), "2Probe");
        // Open below a closed one stays out of sight.
        assert_eq!(names(&["\\tools\\deep"]).len(), 4);
    }
}
