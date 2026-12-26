//! Which jump lists can be read here: how many items each group of every app has, without their names.
fn main() {
    smooth_platform::util::thread("jump", || {
        for a in smooth_platform::apps::installed() {
            let t = std::time::Instant::now();
            let v = smooth_platform::jump::list(&a.id, true);
            if !v.is_empty() {
                let groups: Vec<_> = v.iter().map(|g| format!("{:?} {}", std::mem::discriminant(&g.kind), g.items.len())).collect();
                println!("{}: {} ({} ms)", a.name, groups.join(", "), t.elapsed().as_millis());
            }
        }
        std::process::exit(0);
    });
    std::thread::park();
}
