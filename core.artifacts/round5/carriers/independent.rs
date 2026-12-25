fn pass(s: Option<&String>) -> Option<&String> { s }
fn read(_: &String, _: Option<&String>) {}
fn independent(a: String, flag: bool) {
    let r = &a;
    let choice = if flag { Some(r) } else { None };
    let moved = pass(choice);
    read(r, moved);
}
fn id(s: &String) -> &String { s }
fn input(a: String, b: String, flag: bool) {
    let r = &a;
    let other = &b;
    let choice = if flag { r } else { other };
    let moved = id(choice);
    read(r, Some(other));
    read(moved, None);
}
fn optional(a: String, b: String, flag: bool) {
    let r = &a;
    let other = &b;
    let choice = if flag { Some(r) } else { Some(other) };
    let moved = choice.unwrap();
    read(r, Some(other));
    read(moved, None);
}
fn immediate(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&b) };
    let moved = choice.unwrap();
    read(moved, None);
}
fn single(a: String, b: String, flag: bool) {
    let choice = if flag { &a } else { &a };
    let moved = id(choice);
    read(moved, Some(&b));
}
