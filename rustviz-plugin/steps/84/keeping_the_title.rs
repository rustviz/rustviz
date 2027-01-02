#![allow(unused)]
fn same(p: &mut String) -> &mut String {
    p
}
fn first(p: &mut String) -> &str {
    &p[..1]
}
fn view(p: &String) -> &str {
    p.trim()
}
fn choose<'a>(t: bool, a: &'a mut String, b: &'a mut String) -> &'a mut String {
    if t { a } else { b }
}
fn saved(p: &mut String) -> &str {
    let title = p.trim();
    title
}
fn saved_again(p: &mut String) -> &str {
    let title = p.trim();
    let short = title;
    short
}
fn saved_after_use(p: &mut String) -> &str {
    let title = first(p);
    println!("{title}");
    title
}
fn by_hand(p: &mut String) -> &String {
    let title = &*p;
    title
}
fn sharing_a_name(p: &mut String) -> &String {
    let title: &String = same(p);
    title
}
fn at_the_end(p: &mut String) -> &str {
    let title;
    {
        title = first(p);
    }
    title
}
fn borrow_at_end(p: &mut String) -> &mut String {
    let title = same(p);
    title
}
fn mutable_name(p: &mut String) -> &mut String {
    let title = same(p);
    title.push('!');
    title
}
fn mutable_by_hand(p: &mut String) -> &mut String {
    let title = &mut *p;
    title.push('!');
    title
}
fn through_two_names(p: &mut String) -> &mut String {
    let name = same(p);
    let title = same(name);
    title
}
fn the_same_name(p: &mut String) -> &mut String {
    let title = same(p);
    same(title)
}
fn mutable_inside(p: &mut String) -> &mut String {
    let title;
    {
        let shorter = same(p);
        title = same(shorter);
    }
    title
}
fn through_a_name(p: &mut String) -> &str {
    let title = same(p);
    title.push('!');
    view(title)
}
fn by_a_copy(p: &mut String) -> &str {
    let title = view(p);
    title.trim()
}
fn through_a_shorter_name(p: &mut String) -> &str {
    let title;
    {
        let shorter = same(p);
        title = first(shorter);
    }
    title
}
fn two_names<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a str {
    let red = first(p);
    let blue = first(q);
    if c { red } else { blue }
}
fn saved_before_the_choice<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    let red = same(p);
    let blue = same(q);
    if c { red } else { blue }
}
fn one_name<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    let selected = if c { same(p) } else { same(q) };
    selected.push('.');
    selected
}
fn each_name<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a str {
    let mut title = first(p);
    if c {
        title = first(q);
    }
    title
}
fn another_name<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    let mut title = same(p);
    title.push('!');
    title = same(q);
    title
}
fn both_names<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    let title = choose(c, p, q);
    title
}
fn returned_from_one_side(p: &mut String, c: bool) -> &str {
    if c {
        let q = first(p);
        q
    } else {
        view(p)
    }
}
fn temporary_name(p: &mut String) -> &str {
    {
        let q = first(p);
        q
    }
}
fn with_a_title(p: &mut String) -> &str {
    let q = &*p;
    view(q)
}
fn by_value(p: &mut String) -> &mut String {
    let name = p;
    name
}
fn using_a_number(p: &mut String) -> &str {
    let q = same(p);
    let n = q.len();
    &q[..n]
}
fn already_shared(p: &mut String) -> &str {
    let names = &*p;
    let q = names.trim();
    q
}

fn main() {
    let mut red = String::from("Birds");
    let mut blue = String::from("Trees");
    let title = two_names(true, &mut red, &mut blue);
    println!("{title}");
    one_name(false, &mut red, &mut blue).push('!');
}
