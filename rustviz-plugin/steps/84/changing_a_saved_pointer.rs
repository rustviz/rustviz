#![allow(unused)]
fn same(p: &mut String) -> &mut String {
    p
}
fn first(p: &mut String) -> &str {
    p.trim()
}
fn view(p: &String) -> &str {
    p.trim()
}
fn read(p: &String) {}
fn choose<'a>(c: bool, p: &'a mut String, q: &'a mut String) -> &'a mut String {
    if c { p } else { q }
}
fn new_input<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let short = first(p);
    p = q;
    short
}

fn another_input<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let short = first(p);
    if c {
        p = q;
    }
    short
}

fn one_branch<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let short = first(p);
    if c {
        p = q;
    }
    short
}

fn new_name<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    r = same(q);
    short
}

fn new_name_in_arm<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    if c {
        r = same(q);
    }
    short
}

fn new_name_after_arm<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    if c {
        r = same(q);
    }
    short
}

fn second_read<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let a = first(r);
    r = same(q);
    let b = first(r);
    if c { a } else { b }
}

fn second_value<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    r = same(q);
    let short = first(r);
    short
}

fn changed_after_use<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    r = same(q);
    r.clear();
    short
}

fn after_retirement<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let short;
    {
        let mut r = same(p);
        short = first(r);
        r = same(q);
        r.clear();
    }
    short
}

fn the_same_input<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    r = same(q);
    r.clear();
    let long = first(r);
    long
}

fn one_candidate<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    if c {
        r = same(q);
    }
    short
}

fn short_view<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let r = choose(c, p, q);
    let short = view(r);
    short
}

fn a_shared_view<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let r = view(p);
    let short = q.trim();
    if c { r } else { short }
}

fn other_input<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let r = first(p);
    if c { r } else { first(q) }
}

fn longer_name<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let r = same(p);
    let short = first(r);
    if c { short } else { first(q) }
}

fn different_addresses<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let short = if c { view(p) } else { first(q) };
    short
}

fn changing_a_title<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let mut r = same(p);
    let short = first(r);
    if c {
        r = same(q);
        r.push('!');
    }
    short
}

fn after_a_short_call<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    read(p);
    let short = first(p);
    short
}

fn saved_branch<'a>(
    c: bool,
    mut p: &'a mut String,
    mut q: &'a mut String,
    spare: &'a mut String,
) -> &'a str {
    let r = if c { same(p) } else { same(q) };
    let short = first(r);
    short
}

fn main() {
    let mut a = String::from("red");
    let mut b = String::from("blue");
    let mut spare = String::from("green");
    let answer = new_name(true, &mut a, &mut b, &mut spare);
    println!("{answer}");
}
