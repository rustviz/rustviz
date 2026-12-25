fn size(o: Option<String>) -> usize {
    let Some(s) = o else { return 0 };
    s.len()
}
fn renew(mut s: String) {
    s = s.clone();
    drop(s);
}
fn two(s: String) {
    let mut t = s;
    drop(t); t = String::new(); drop(t);
}
fn accept(_: String, _: String) {}
fn arguments(mut s: String) {
    accept(s, { s = String::from("end"); s });
}
fn inspect(o: Option<String>) -> usize {
    match o {
        Some(s) if s.is_empty() => s.len(),
        _ => 0,
    }
}
fn either(s: String, c: bool) {
    if c { drop(s) } else { drop(s) }
}
fn again(mut s: String, c: bool) {
    while c { drop(s); s = String::new(); }
    drop(s)
}
fn lengths(s: String) -> usize {
    s.len() + s.len()
}
fn one(o: Option<String>) -> usize {
    if let Some(s) = o { s.len() } else { 0 }
}
fn separate(mut s: String) {
    drop(s);
    s = String::new();
    drop(s);
}
fn unguarded(mut v: Vec<usize>, n: Option<usize>) -> Option<()> {
    v.push(n?);
    Some(())
}
fn first(_: String, _: usize) {}
fn change(mut s: String) {
    first(s, { s = String::new(); s.len() });
    drop(s);
}
fn guard(x: Option<String>) {
    match x {
        Some(mut s) if s.is_empty() => { s.clear(); }
        _ => {}
    }
}
fn fields(a: String, b: String, c: String) {
    let x: String;
    (x, _, _) = (a, b, c);
    drop(x);
}
enum E { Three(String, String, String) }
fn parts(e: E) {
    let E::Three(a, _, _) = e;
    drop(a);
}
