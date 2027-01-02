#![allow(unused)]

fn show(n: i32) {}

fn first(a: &mut Option<String>) -> &mut Option<String> { a }

fn saved(mut a: Option<String>) {
    let p = first(&mut a);
    if let None = a {
        show(0);
    }
}

fn untouched(mut a: Option<String>) {
    let p = &mut a;
    match a {
        _ => { *p = None; }
    }
}

fn selected(mut a: Option<String>, mut b: Option<String>, c: bool) {
    let p = if c { &mut a } else { &mut b };
    match a {
        None => show(1),
        _ => show(2),
    }
}

fn first_read(mut a: Option<String>, c: bool) {
    let p = &mut a;
    if c {
        if let None = a { show(0); }
    }
    match a {
        None => show(1),
        _ => show(2),
    }
}
