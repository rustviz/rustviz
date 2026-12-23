struct Rec { x: String }
fn f(a: Rec, b: Rec, flag: bool) {
    if flag {
        let x = a;
        let read = || x.x.len();
        let x = read();
        drop(x);
    } else {
        let mut x = b;
        let mut write = || x.x.clear();
        write();
        let x = x.x;
        drop(x);
    }
}
