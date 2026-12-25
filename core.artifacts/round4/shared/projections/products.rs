static DATA: String = String::new();
static OTHER: String = String::new();
fn take(_: Option<&String>) {}
fn read(_: &String) {}
fn optional_first(c: bool) {
    let direct = &DATA;
    let opt = if c { Some(direct) } else { None };
    let pair = (opt, direct);
    let choice = pair.0;
    take(choice);
}
fn different_siblings(c: bool) {
    let left = &DATA;
    let right = &OTHER;
    let mixed = if c { Some(left) } else { Some(right) };
    let pair = (left, mixed, right);
    let choice = pair.1;
    take(choice);
}
fn nested(c: bool) {
    let direct = &DATA;
    let opt = if c { Some(direct) } else { None };
    let pair = (Some(direct), (opt, direct));
    let r = pair.1.0;
    take(r);
}
fn always_second(c: bool) {
    let fixed = &DATA;
    let opt = if c { Some(fixed) } else { None };
    let pair = (opt, fixed);
    let r = pair.1;
    read(r);
}
