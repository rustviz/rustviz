fn see(_: &String) {}
fn test(_: &String) -> bool { true }

fn copied(s: &mut String, choose: bool) {
    let r = &*s;
    let q = r;
    if choose {
        see(r);
        s.clear();
    } else {
        see(q);
        s.clear();
    }
}
