#![allow(unused)]
fn first(p: &mut String) -> &str {
    p.trim()
}
fn same(p: &mut String) -> &mut String {
    p
}
fn view(p: &String) -> &str {
    p.trim()
}
fn read(x: &str) {}
fn one_lifetime<'a>(mut p: &'a mut String, q: &'a mut String, r: &'a mut String) -> &'a str {
    let a = first(p);
    p = q;
    p.clear();
    a
}
fn independent<'a>(mut p: &'a mut String, q: &'a mut String, r: &'a mut String) -> &'a str {
    p = q;
    p.push('!');
    first(r)
}
fn first_name<'a>(mut p: &'a mut String, q: &'a mut String, r: &'a mut String) -> &'a str {
    let a = first(r);
    p = q;
    p.clear();
    a
}
fn both_names<'a>(mut p: &'a mut String, mut q: &'a mut String, r: &'a mut String) -> &'a str {
    q = r;
    p = q;
    p.clear();
    first(p)
}
fn choose_one<'a>(
    ready: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    r: &'a mut String,
) -> &'a str {
    let title = same(r);
    if ready {
        p = title;
    } else {
        q = title;
    }
    first(p)
}
fn two_inputs<'a>(
    mut p: &'a mut String,
    mut q: &'a mut String,
    r: &'a mut String,
    s: &'a mut String,
) -> &'a str {
    p = r;
    q = p;
    first(s)
}
fn depends_on_one<'a, 'b>(mut p: &'a mut String, q: &'a mut String, r: &'b mut String) -> &'b str {
    p = q;
    p.push('!');
    first(r)
}
fn different_lifetimes<'a: 'b, 'b>(
    mut p: &'a mut String,
    q: &'a mut String,
    r: &'b mut String,
) -> &'b str {
    p = q;
    p.push('!');
    first(r)
}
fn two_calls<'a: 'b, 'b>(mut p: &'a mut String, q: &'a mut String, r: &'b mut String) -> &'b str {
    p = q;
    let v = view(r);
    read(v);
    first(p)
}
fn changing_a_shared_name<'a>(mut p: &'a String, q: &'a mut String, r: &'a mut String) -> &'a str {
    p = &*q;
    view(p)
}
fn passing_an_address<'a>(mut p: &'a str, q: &'a mut String, r: &'a mut String) -> &'a str {
    p = first(q);
    p
}
fn keeping_an_address<'a>(mut p: &'a str, q: &'a mut String, r: &'a mut String) -> &'a str {
    p = first(q);
    first(r)
}
fn last_name<'a>(mut p: &'a mut String, q: &'a mut String, r: &'a mut String) -> &'a mut String {
    let a = same(p);
    p = q;
    p.push('!');
    a
}
fn changing_a_label<'a>(mut name: &'a String, entry: &'a String, p: &'a mut String) -> &'a String {
    name = entry;
    name
}
fn main() {
    let mut a = String::from("One");
    let mut b = String::from("Two");
    let mut c = String::from("Three");
    let title = one_lifetime(&mut a, &mut b, &mut c);
    println!("{title}");
}
