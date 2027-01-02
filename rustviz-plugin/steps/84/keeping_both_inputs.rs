#![allow(unused)]
fn same(s: &mut String) -> &mut String {
    s
}
fn given<'a>(a: &'a mut String, read: &'a String) -> &'a mut String {
    a
}
fn last<'a>(a: &'a String, b: &'a mut String) -> &'a mut String {
    b
}
fn asked<'a>(a: &'a mut String, b: &'a String, c: &'a String) -> &'a mut String {
    a
}
fn owners(mut a: String, mut b: String) {
    let q = given(&mut a, &b);
    q.clear();
    a.clear();
    b.clear();
}
fn forward(a: &mut String, b: &mut String) {
    let q = same(given(a, b));
    q.clear();
    a.clear();
    b.clear();
}
fn backwards(a: &mut String, b: &mut String) {
    let q = last(a, b);
    q.clear();
    a.clear();
    b.clear();
}
fn read_only(a: &mut String, b: &mut String) {
    let q: &String = given(a, b);
    println!("{q}");
    a.clear();
    b.clear();
}
fn original(a: &mut String, b: &mut String) {
    let q = given(a, &*b);
    q.clear();
}
fn saved(a: &mut String, b: &mut String) {
    let r = &*b;
    let q = given(a, r);
    q.clear();
}
fn repeated(a: &mut String, b: &mut String) {
    let q = asked(a, &*b, &*b);
    q.clear();
}
fn twice(a: &mut String, b: &mut String) {
    let r = &*b;
    let q = asked(a, r, r);
    q.clear();
}
fn common(a: &mut String, b: &String) {
    let q = given(a, b);
    q.clear();
}
fn back<'a>(a: &'a mut String, b: &'a mut String) -> &'a mut String {
    given(a, b)
}
fn given_back<'a>(a: &'a mut String, b: &'a String) -> &'a mut String {
    given(a, b)
}
fn later<'a>(a: &'a mut String, b: &'a mut String) -> &'a mut String {
    same(given(a, b))
}
fn no_name(a: &mut String, b: &mut String) {
    given(a, b).push('!');
}
fn from_a_call(a: &mut String, b: &mut String) {
    let q = last(same(b), a);
    q.clear();
}
fn reborrow(a: &mut String, b: &mut String) {
    let q = given(a, b);
    let r = &mut *q;
    r.clear();
    a.clear();
    b.clear();
}
fn tied_again(a: &mut String, b: &mut String, c: &mut String) {
    let q = given(a, b);
    let r = given(q, c);
    r.clear();
    a.clear();
    b.clear();
    c.clear();
}
fn one_name(flag: bool, a: &mut String, b: &mut String, c: &mut String) {
    let q = if flag { given(a, b) } else { given(a, c) };
    q.clear();
}
fn shared_after(a: &mut String, b: &mut String) {
    let q = given(a, b);
    let r = &*q;
    println!("{r}");
    b.clear();
}
fn held_through_a_move(a: &mut String, b: &mut String) {
    let q = given(a, b);
    let r = q;
    let p = &*r;
    println!("{p}");
    b.clear();
}
fn last_input(a: &mut String, b: &mut String) {
    let r = &*b;
    let q = given(a, r);
    let next = &mut *q;
    next.clear();
    b.clear();
}
fn sent_again(a: &mut String, b: &mut String) {
    let q = given(a, b);
    let next = same(q);
    next.clear();
    b.clear();
}
fn shared_first(a: &mut String, b: &mut String) {
    let r = &*b;
    let q = last(r, a);
    q.clear();
    b.clear();
}
fn twice_at_the_end(a: &mut String, b: &mut String) {
    let q = asked(a, &*b, &*b);
    q.clear();
    b.clear();
}
fn at_a_later_call(a: &mut String, b: &mut String) {
    let r = &*b;
    let q = given(a, r);
    println!("{q}");
    b.clear();
}
fn write_title<'a>(a: &'a mut String, suffix: &'a str) -> &'a mut String {
    a.push_str(suffix);
    a
}
fn from_text(a: &mut String) {
    let q = write_title(a, "!");
    q.clear();
}
fn note(a: &mut String, b: &String) {
    let q = write_title(a, b.trim());
    q.clear();
}
fn from_a_name(a: &mut String, b: &mut String) {
    let word = b.trim();
    let q = write_title(a, word);
    q.clear();
    b.clear();
}
fn library(flag: bool, a: &mut String, b: &mut String, c: &mut String) {
    let word = if flag { &*b } else { &*c };
    let q = given(a, word);
    q.clear();
}
fn extra_text(flag: bool, a: &mut String, b: &mut String) {
    let word = if flag { b.trim() } else { "" };
    let q = write_title(a, word);
    q.clear();
}
fn chosen(flag: bool, a: &mut String, b: &mut String, c: &mut String) {
    let q = given(a, if flag { &*b } else { &*c });
    q.clear();
}
fn chosen_first(flag: bool, a: &mut String, b: &mut String, c: &mut String) {
    let q = given(if flag { a } else { b }, c);
    q.clear();
}
fn another_way(flag: bool, a: &mut String, b: &mut String, c: &mut String) {
    let r = if flag { &*b } else { &*c };
    let q = given(a, r);
    let p = &mut *q;
    p.clear();
    b.clear();
    c.clear();
}
