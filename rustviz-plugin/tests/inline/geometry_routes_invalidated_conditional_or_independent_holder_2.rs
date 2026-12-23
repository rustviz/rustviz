static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = if b { DATA.get() } else { Some(&fallback) };
    if a != b {
        match &choice { _ => {} }
    }
    drop(fallback);
}
