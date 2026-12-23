#[repr(i16)]
enum Task { Text(String) = 17, Sleep = -3, Ping(u8, bool) = 25 }
fn test(v: Task) {
    match v {
        Task::Sleep => return,
        Task::Ping(a, b) => { let _ = (a,b); return; }
        Task::Text(ref s) => { let k = s.len(); }
    }
}
