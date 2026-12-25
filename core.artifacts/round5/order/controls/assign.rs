fn right_first(mut names: Vec<String>, mut s: String) {
    names[{ s = String::new(); 0 }] = s;
    drop(s);
}
fn before(mut names: Vec<String>, s: String) {
    names[{ drop(s); 0 }] = s.clone();
}
fn twice(x: i32, flag: bool) -> (i32, i32) {
    if flag { (x, x) } else { (x, x) }
}
fn drop_two(a: String, b: String, c: bool) {
    let mut s = String::new();
    if c { s = a; } else { s = b; }
    drop(s);
}
