struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
enum Reply { Ok(Guard, usize), Err }
fn measure(r: &Reply) -> usize {
    match r { Reply::Ok(_, n) => *n, Reply::Err => 0 }
}
fn f() {
    let n = measure(&Reply::Ok(Guard(6), 5));
    drop(n);
}
