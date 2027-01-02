#![allow(unused)]

fn show(s: &String) {}
fn send(s: String) {}

fn give(opt: Option<String>) {
    match opt {
        Some(s) => send(s),
        None => (),
    }
}

fn read(opt: &Option<String>) {
    match opt {
        Some(s) => show(s),
        None => (),
    }
}

fn append(opt: &mut Option<String>) {
    if let Some(text) = opt {
        text.push('!');
    }
}

fn explicit(opt: &mut Option<String>) {
    if let &mut Some(ref mut text) = opt {
        text.clear();
    }
}

fn later(mut opt: Option<String>) {
    let p = &opt;
    match p {
        Some(s) => show(s),
        None => (),
    }
    opt = None;
}
