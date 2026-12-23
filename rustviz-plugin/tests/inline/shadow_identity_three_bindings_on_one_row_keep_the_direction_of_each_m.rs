fn f(s: String, c: bool) {
    let s = if c { let s = s; s } else { let mut s = s.clone(); s.push('q'); s };
    drop(s);
}
