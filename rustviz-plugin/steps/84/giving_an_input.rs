#![allow(unused)]
fn heading<'a>(long: bool, a: &'a mut String, b: &'a mut String) -> &'a str {
    if long {
        a.push('.');
        a.trim()
    } else {
        b.trim()
    }
}
fn one<'a>(a: &'a mut String, b: &'a mut String) -> &'a str {
    a.trim()
}
fn other<'a>(a: &'a mut String, b: &'a String) -> &'a str {
    b.trim()
}
fn title<'a>(a: &'a mut String, b: &'a String) -> &'a str {
    a.trim()
}
fn combined<'a>(long: bool, a: &'a mut String, b: &'a String) -> &'a str {
    if long { a.trim() } else { b.trim() }
}
fn give<'a>(a: &'a mut String, read: &String) -> &'a mut String {
    a.push_str(read);
    a
}
fn show<'a>(a: &'a mut String, read: &String) -> &'a str {
    a.push_str(read);
    a.trim()
}
fn give_one<'a>(a: &'a mut String, read: &'a String) -> &'a mut String {
    a.push_str(read);
    a
}
fn read_from<'a>(scratch: &mut String, read: &'a String) -> &'a str {
    scratch.push('.');
    read.trim()
}
fn show_both<'a>(t: bool, a: &'a mut String, b: &'a mut String) -> &'a str {
    heading(t, a, b)
}
fn shorter<'a: 'b, 'b>(p: &'a mut String) -> &'b str {
    p.trim()
}
fn two_shared<'a: 'b, 'b>(p: &'a mut String, q: &'b String) -> &'b str {
    p.trim()
}
fn from_both(t: bool, p: &mut String, q: &mut String) {
    let title = heading(t, p, q);
    println!("{title}");
    p.clear();
    q.clear();
}
fn two_owners(t: bool, mut p: String, mut q: String) {
    let title = heading(t, &mut p, &mut q);
    println!("{title}");
    p.clear();
    q.clear();
}
fn first_one(p: &mut String, q: &mut String) {
    let title = one(p, q);
    println!("{title}");
    p.clear();
    q.clear();
}
fn from_different(t: bool, p: &mut String, q: &mut String) {
    let title = combined(t, p, q);
    println!("{title}");
    p.clear();
    q.clear();
}
fn share_the_second(t: bool, mut p: String, mut q: String) {
    let title = combined(t, &mut p, &q);
    println!("{title}");
    p.clear();
    q.clear();
}
fn a_needed_view(a: &mut String, b: &mut String) {
    let q = give_one(a, b);
    q.push('!');
    a.clear();
    b.clear();
}
fn a_free_view(a: &mut String, b: &mut String) {
    let q = give(a, b);
    b.clear();
    q.push('!');
    a.clear();
}
fn a_free_input(a: &mut String, b: &mut String) {
    let q = read_from(a, b);
    a.clear();
    println!("{q}");
    b.clear();
}
fn the_second_title(mut a: String, b: &String) {
    let q = title(&mut a, b);
    println!("{q}");
    a.clear();
}
