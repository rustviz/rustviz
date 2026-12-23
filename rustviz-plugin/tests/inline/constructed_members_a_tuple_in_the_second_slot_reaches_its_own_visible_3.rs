struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f() {
    let r = &(Guard(6), Guard(7)).0;
    let v = &vec![Guard(8)];
    let _ = r.0 + v[0].0;
}
