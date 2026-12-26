fn owned(s: String) {
    if let _ = () {
    } else {
        drop(s);
    }
    let k = 0;
}
fn assigned() {
    let s;
    if let _ = () {
        s = String::new();
    }
    let k = 0;
}
fn changed(mut s: String) {
    if let _ = () {} else { drop(s); }
    s = String::new();
}
fn shadow(s: String,n:u8) {
    match n {
        _ => {}
        1 => drop(s),
    }
    let k = 0;
}
fn mentioned(mut t: (String, String)) {
    let r = &t.1;
    drop(r);
    let ((x, _) | (_, x)) = t;
    drop(x);
    t = (String::new(), String::new());
}
fn unseen(mut t: (String, String)) {
    let ((x, _) | (_, x)) = t;
    drop(x);
    t = (String::new(), String::new());
}
