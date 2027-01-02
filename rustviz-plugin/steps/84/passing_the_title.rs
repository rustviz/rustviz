#![allow(unused)]

fn same(p: &mut String) -> &mut String {
    p
}

fn view(p: &String) -> &str {
    p.trim()
}

fn first(p: &mut String) -> &str {
    &p[..1]
}

fn select<'a>(c: bool, a: &'a mut String, b: &'a mut String) -> &'a mut String {
    if c { a } else { b }
}

fn add_letter(p: &mut String) {
    p.push('!');
}

fn read(s: &String) {
    println!("{s}");
}

fn changed(mut title: String) {
    same(&mut title).push('!');
    println!("{title}");
}

fn from_another(p: &mut String) {
    same(p).push('!');
    p.clear();
}

fn length(p: &mut String) {
    let n = same(p).len();
    p.clear();
}

fn twice(p: &mut String) {
    same(same(p)).push('!');
    p.clear();
}

fn passed(p: &mut String) {
    add_letter(same(p));
    p.clear();
}

fn passed_twice(p: &mut String) {
    let q = same(same(p));
    q.push('!');
    p.clear();
}

fn choose_one(c: bool, p: &mut String, q: &mut String) {
    select(c, p, q).push('!');
    p.clear();
    q.clear();
}

fn both_needed(c: bool, p: &mut String, q: &mut String) {
    let r = same(select(c, p, q));
    r.clear();
    p.clear();
    q.clear();
}

fn first_one(p: &mut String) {
    let q = first(same(p));
    println!("{q}");
    p.clear();
}

fn shared(p: &mut String) {
    let q = view(same(p));
    println!("{q}");
    p.clear();
}

fn as_shared(p: &mut String) {
    read(same(p));
    p.clear();
}

fn shared_instead(p: &mut String) {
    let q: &String = same(p);
    println!("{q}");
    p.clear();
}

fn print_a_number(p: &mut String) {
    println!("{}", same(p).len());
    p.clear();
}

fn test_a_title(c: bool, p: &mut String) {
    if c && same(p).is_empty() {
        p.push('!');
    }
}

fn two_owner_names(mut a: String, mut b: String) {
    let mut p = same(&mut a);
    p.push('!');
    p = same(&mut b);
    p.push('!');
    println!("{a} {b}");
}

fn last_new_name(p: &mut String) {
    let mut q = same(p);
    q.push('!');
    q = same(p);
    q.push('!');
    p.clear();
}

fn one_pointer(p: &mut String) {
    let mut q = same(p);
    q = same(q);
    q.push('!');
    p.clear();
}
