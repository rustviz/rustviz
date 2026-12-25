static GLOBAL: String = String::new();
fn see(_: Option<&String>) {}
fn see_both(_: (Option<&String>, &String)) {}
fn pass(s: Option<&String>) -> Option<&String> { s }
fn local(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&b) };
    see(choice);
}
fn same(a: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&a) };
    see(choice);
}
fn optional(a: String, flag: bool) {
    let choice = if flag { Some(&a) } else { None };
    see(choice);
}
fn global(a: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&GLOBAL) };
    see(choice);
}
fn through_call(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&b) };
    let result = pass(choice);
    see(result);
}
fn moved(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&b) };
    let copied = choice;
    see(copied);
}
fn both(a: String, b: String) {
    let pair = (Some(&a), &b);
    see_both(pair);
}
fn distinct_fields(a: String, b: String, flag: bool) {
    let opt = if flag { Some(&a) } else { None };
    let pair = (opt, &b);
    see_both(pair);
}
fn over_write(a: String, b: String, flag: bool) {
    let mut choice = Some(&a);
    if flag { choice = Some(&b); }
    see(choice);
}
fn successive(a: String, b: String, flag: bool) {
    let mut choice = if flag { Some(&a) } else { Some(&b) };
    see(choice);
    choice = Some(&b);
    see(choice);
}
fn again(a: String, b: String, mut flag: bool) {
    let mut choice = Some(&a);
    while flag {
        choice = Some(&b);
        flag = false;
    }
    see(choice);
}
