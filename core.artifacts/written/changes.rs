// Only compiled. The only use of r on each arm is the call to inspect.
fn inspect(_: &String) {}

pub fn split(mut s: String, choose: bool) {
    let r = &s;
    if choose {
        inspect(r);
        let _free = 1;
    } else {
        let _busy = 2;
        inspect(r);
    }
    let pair = (s.len(), s.len());
    let moved = s;
    drop(moved);
    let _ = pair;
}
