//! How long it takes to look into the places of the classic menu. Says how many things there are, not which.
fn main() {
    smooth_platform::util::thread("look", || {
        for p in ["shell:MyComputerFolder", "shell:Personal", "shell:Downloads", "shell:ControlPanelFolder", r"C:\"] {
            let t = std::time::Instant::now();
            println!("{p}: {} in {:?}", smooth_platform::folders::list(p).len(), t.elapsed());
        }
    });
    std::thread::sleep(std::time::Duration::from_secs(25));
}
