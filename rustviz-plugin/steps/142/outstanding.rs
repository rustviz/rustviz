#![allow(unused)]
enum Page { Title(String), Blank, Index }
enum Pair { Both(String, String), Empty, Pending }
fn post(s: String) {}
fn look(c: &Page) {}
fn read(s: &String) {}

fn pending(c: Page, send: bool) {
    if send {
        if let Page::Title(t) = c { post(t); }
    } else {
        match c {
            Page::Title(_) | Page::Blank => (),
            Page::Index => (),
        }
    }
}

fn keeping(mut c: Page, send: bool) {
    if send {
        if let Page::Title(t) = c { post(t); }
    } else {
        match c {
            Page::Blank | Page::Title(_) => look(&c),
            Page::Index => (),
        }
    }
    c = Page::Blank;
    look(&c);
}

fn shared(c: Pair, send: bool) {
    if send {
        if let Pair::Both(t, _) = c { post(t); }
    } else {
        if let Pair::Empty | Pair::Both(..) = c {}
    }
}

fn remainder(c: Page, send: bool) {
    if send {
        if let Page::Title(t) = c { post(t); }
    } else {
        match c {
            Page::Index => (),
            Page::Title(_) | _ => look(&c),
        }
    }
}

fn where_to(c: Page, send: bool) {
    if send {
        match c {
            Page::Blank | Page::Title(_) => (),
            _ => (),
        }
    } else {
        if let Page::Title(t) = c { read(&t); }
    }
}

fn rerun(c: Page, send: bool) {
    if send {
        match c {
            Page::Blank | Page::Title(_) => (),
            _ => (),
        }
        if let Page::Blank | Page::Title(_) = c {}
    } else {
        if let Page::Title(t) = c { read(&t); }
    }
}
