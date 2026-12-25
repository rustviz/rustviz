static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
static FLAG: bool = false;
fn read(_: Option<&Vec<u8>>) {}
fn direct() {
    let r = DATA.get();
    read(r);
}
fn joined(fallback: Vec<u8>) {
    let r = DATA.get().or_else(|| Some(&fallback));
    read(r);
}
fn one_way(fallback: Vec<u8>) {
    let r = if FLAG { DATA.get() } else { Some(&fallback) };
    read(r);
}
fn old_result() {
    let mut r = DATA.get();
    if FLAG { r = None; }
    read(r);
}
fn unused() {
    let _t = DATA.get();
    let _other = FLAG;
}
