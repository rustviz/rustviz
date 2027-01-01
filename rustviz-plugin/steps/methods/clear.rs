fn restart(mut text: String) -> usize {
    let s = &mut text;
    let old = &*s;
    let n = old.len();
    s.clear();
    n
}

fn direct(mut s: String) -> usize {
    let old = &s;
    let n = old.len();
    s.clear();
    n
}

fn again(mut text: String) {
    let s = &mut text;
    let old = &*s;
    let n = old.len();
    s.clear();
    s.reserve(n);
}
