static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = DATA.get().or_else(|| Some(&fallback));
    if !b {
        match &choice { _ => {} }
    }
    drop(fallback);
}
