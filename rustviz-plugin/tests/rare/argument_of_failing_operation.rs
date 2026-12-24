pub fn explicit(ok: bool, s: String) {
    if !ok { drop(s); panic!("rejected"); }
    drop(s);
}
pub fn separate(ok: bool, s: String) {
    if !ok {
        drop(s);
        panic!("rejected");
    }
    drop(s);
}
pub fn message(ok: bool, s: String) {
    assert!(ok, "{}", s);
    drop(s);
}
pub fn debug(ok: bool, s: String) {
    debug_assert!({ drop(s); ok });
}

pub fn after(a: &[u8], ok: bool) -> u8 {
    let x = &a[0];
    if !ok { panic!("rejected") } *x
}
