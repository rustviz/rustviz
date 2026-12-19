fn paths(flag: bool, s: String) -> usize {
    if flag {
        std::hint::black_box(&s);
    } else {
        std::hint::black_box(flag);
    }
    s.len()
}
fn mixed(flag: bool, values: &mut Vec<usize>) {
    if flag {
        values.push(values.len());
    }
}
fn branch_setup(flag: bool, source: Vec<String>) {
    if flag {
        for s in source { drop(s); }
    }
}
fn guarded(flag: bool, other: bool) -> usize {
    let x = if flag { 1usize } else { 0usize };
    if other { return x; }
    x + 1
}
fn scope(_left: String, _right: String) {}
