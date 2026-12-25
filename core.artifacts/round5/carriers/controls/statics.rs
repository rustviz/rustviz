static SOURCE: String = String::new();
static OTHER: String = String::new();
fn read(_: &String) {}
fn reads() {
    let a = &SOURCE;
    read(a);
    let b = &SOURCE;
    read(b);
}
fn both() {
    let a = &SOURCE;
    let b = &SOURCE;
    read(a);
    read(b);
}
fn choice(c: bool) {
    let r = if c { &SOURCE } else { &OTHER };
    read(r);
}
fn copied() {
    let a = &SOURCE;
    let b = a;
    read(b);
}
fn overwrite() {
    let mut a = &SOURCE;
    read(a);
    a = &OTHER;
    read(a);
}
fn unused() {
    let _dormant = &SOURCE;
    read(&OTHER);
}
fn optional(c: bool) {
    let a = if c { Some(&SOURCE) } else { None };
    drop(a);
}
fn same(c: bool) {
    let r = if c { &SOURCE } else { &SOURCE };
    read(r);
}
fn selected(c: bool) {
    let mut a = &SOURCE;
    if c { a = &OTHER; }
    read(a);
}
fn another_holder(c: bool) {
    let a = &SOURCE;
    let b = if c { Some(a) } else { None };
    read(a);
    drop(b);
}
fn select_sibling(c: bool) {
    let a = &SOURCE;
    let b = if c { Some(a) } else { None };
    if c { read(a); }
    drop(b);
}
