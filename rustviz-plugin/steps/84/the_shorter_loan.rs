#![allow(unused)]
fn shorter<'long: 'short, 'short>(a: &'long mut String) -> &'short str {
    a.trim()
}
fn shorten<'long: 'short, 'short>(a: &'long mut String) -> &'short mut String {
    a
}
fn choice<'long: 'short, 'short>(
    a: &'long mut String,
    b: &'short mut String,
) -> &'short mut String {
    if a.is_empty() { b } else { a }
}
fn name<'long: 'short, 'short>(a: &'long mut String, b: &'short String) -> &'short str {
    a.trim()
}
fn other<'long: 'short, 'short>(a: &'long mut String, b: &'short String) -> &'short str {
    b.trim()
}
fn by_length<'long: 'short, 'short>(a: &'long mut String, b: &'short String) -> &'short str {
    if a.len() >= b.len() {
        a.trim()
    } else {
        b.trim()
    }
}
fn again<'long: 'short, 'short>(a: &'long mut String, b: &'short String) -> &'short str {
    name(a, b)
}
fn later<'long: 'short, 'short>(a: &'long mut String, b: &'short mut String) -> &'short str {
    name(a, b)
}
fn after<'long: 'short, 'short>(a: &'long mut String, b: &'short mut String) -> &'short mut String {
    choice(a, b)
}
fn repeat<'long: 'middle, 'middle: 'short, 'short>(
    a: &'long mut String,
    b: &'short mut String,
) -> &'short mut String {
    choice(a, b)
}
fn both<'long: 'short, 'short: 'long>(
    a: &'long mut String,
    b: &'short mut String,
) -> &'short mut String {
    choice(a, b)
}
fn written_after<'long, 'short>(a: &'long mut String, b: &'short mut String) -> &'short mut String
where
    'long: 'short,
{
    choice(a, b)
}
fn order<'a, 'b: 'a>(a: &'a mut String, b: &'b String) -> &'a mut String {
    a.push_str(b);
    a
}
fn one_place(p: &mut String) {
    let q = shorten(p);
    q.clear();
    p.clear();
}
fn two_places(p: &mut String, q: &mut String) {
    let r = choice(p, q);
    r.clear();
    p.clear();
    q.clear();
}
fn saved(p: &mut String, q: &mut String) {
    let r = by_length(p, q);
    println!("{r}");
    p.clear();
    q.clear();
}
fn shared(p: &mut String, q: &mut String) {
    let r = name(p, q);
    println!("{r}");
    p.clear();
    q.clear();
}
fn two_mutable(p: &mut String, q: &mut String) {
    let r = later(p, q);
    println!("{r}");
    p.clear();
    q.clear();
}
fn keep_them(p: &mut String, q: &mut String) {
    let r = order(p, q);
    r.clear();
}
fn mutual(p: &mut String, q: &mut String) {
    let r = both(p, q);
    r.clear();
}
