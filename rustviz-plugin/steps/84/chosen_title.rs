#![allow(unused)]

fn choose<'a>(first: &'a str, second: &'a str, prefer: bool) -> &'a str {
    if prefer && !first.is_empty() { first } else { second }
}

fn show(name: &str) {
    println!("{name}");
}

fn cover(first: bool, old: bool, mut a: String, mut b: String) {
    let mut title = &a;
    let name = choose(title, &b, first && {
        title = &b;
        !title.is_empty()
    });
    if old || !name.is_empty() {
        show(name);
    }
    a.push('!');
    b.push('?');
    // show(name);
}

fn another_cover(first: bool, changed: bool, mut a: String, mut b: String) {
    let mut title = choose(&a, &b, first);
    let printed = changed && {
        title = choose(&b, &b, !first);
        show(title);
        true
    };
    show(title);
    a.push('!');
    b.push('?');
    // show(title);
}

fn saved<'a>(first: bool, old: bool, a: &'a str, b: &'a str) -> &'a str {
    let mut title = a;
    let change = old || {
        title = choose(b, a, first && !b.is_empty());
        true
    };
    title
}
