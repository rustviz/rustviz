#![allow(unused)]
fn show(s: &String) {}
fn use_number(n: i32) {}
fn replace(o: &mut Option<String>) { *o = None; }

fn by_number(p: &Option<i32>) {
    match *p {
        Some(n) => use_number(n),
        _ => (),
    }
}

fn pair(p: &mut Option<(String, String)>) {
    match *p {
        None => (),
        Some((ref mut first, ref mut last)) => {
            first.push('a');
            last.push('b');
        }
    }
}

fn by_name(p: &Option<String>) {
    match *p {
        Some(ref text) => show(text),
        None => (),
    }
}

fn change(p: &mut Option<String>) {
    match *p {
        Some(ref mut text) => text.clear(),
        ref mut slot => replace(slot),
    }
}

fn grouped(p: &mut Option<String>) {
    if let Some(
        ref mut text
    ) = (
        *(
            p
        )
    ) {
        text.push('!');
    }
    replace(p);
}

fn fallback(p: &i32) {
    match *p {
        0 => (),
        n => use_number(n),
    }
}
