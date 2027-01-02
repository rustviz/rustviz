#![allow(unused)]
#[derive(Copy, Clone)]
struct Pair {
    x: i32,
    y: i32,
}

fn see(n: &String) {}

fn through(p: &mut Option<String>) {
    let first = &mut *p;
    match p {
        Some(t) => see(t),
        None => (),
    }
}

fn through_star(p: &mut Option<String>) {
    let first = &mut *p;
    match *p {
        Some(ref t) => see(t),
        None => (),
    }
}

fn both(mut o: Option<String>) {
    let p = &mut o;
    let first = &mut *p;
    match *p {
        Some(_) => (),
        None => (),
    }
    o = None;
}

fn on_one(mut o: Option<String>, flag: bool) {
    let p = &mut o;
    let first = &mut *p;
    if flag {
        match p {
            Some(t) => see(t),
            None => (),
        }
    }
    match p {
        Some(_) => (),
        None => (),
    }
}

fn indirect_projected(p: &mut Option<String>) {
    if let Some(first) = p {
        match p {
            Some(t) => see(t),
            None => (),
        }
    }
}

fn direct_projected(mut o: Option<String>) {
    if let Some(ref mut first) = o {
        if let Some(ref t) = o {
            see(t);
        }
    }
}

fn copy_field(mut p: Pair) {
    p.x = 1;
    let first = &mut p.x;
    let other = p;
}

fn copy_first(mut p: Pair) {
    p.x = 1;
    let first = &mut p;
    let other = p.x;
}
