#![allow(unused)]
enum Letter { A(String), B(String), C, D(String), E }
enum Parcel { Box(String, String), Empty, Tag(String), Mark }
fn post(s: String) {}
fn read(s: &String) {}
fn look(s: &Letter) {}
fn accept(s: Letter) {}
fn number(n: i32) {}
fn fresh() -> Letter { Letter::A(String::new()) }

fn pair(c: Letter) {
    match c {
        Letter::B(_) | Letter::A(_) => accept(c),
        other => accept(other),
    }
}

fn three(c: Letter) {
    match c {
        Letter::A(s) => post(s),
        Letter::C | Letter::B(_) | Letter::E => look(&c),
        Letter::D(s) => post(s),
    }
}

fn moved(mut c: Letter) {
    match c {
        Letter::A(s) => post(s),
        Letter::D(_) | Letter::C => (),
        Letter::B(s) => post(s),
        _ => (),
    }
    c = Letter::C;
}

fn private(c: Letter) {
    match c {
        Letter::C | Letter::D(_) => (),
        Letter::B(s) => post(s),
        _ => (),
    }
}

fn two_tests(c: Letter, flag: bool) {
    if flag {
        if let Letter::B(s) = c {
            post(s);
        }
    } else {
        match c {
            Letter::B(_) | Letter::C => (),
            _ => (),
        }
    }
}

fn split(c: Parcel, flag: bool) {
    if flag {
        if let Parcel::Box(s, _) = c { post(s); }
    } else {
        if let Parcel::Mark | Parcel::Box(..) = c { number(3); }
    }
}

fn in_reference(mut c: Letter) {
    let p = &c;
    match p {
        Letter::B(_) | Letter::A(_) => c = Letter::C,
        Letter::D(_) => look(p),
        Letter::E | Letter::C => c = Letter::E,
    }
}

fn mentioned(mut c: Letter) {
    let p = &mut c;
    match *p {
        Letter::C | Letter::E => *p = Letter::C,
        _ => c = Letter::E,
    }
    look(&c);
}

fn full(mut c: Letter) {
    let p = &c;
    match *p {
        Letter::D(_) | Letter::A(_) | Letter::B(_) => c = Letter::C,
        Letter::E | Letter::C => c = Letter::E,
    }
}

fn outer(c: Letter) {
    match c {
        name @ (Letter::B(_) | Letter::A(_)) => accept(name),
        _ => (),
    }
}

fn outer_ref(mut c: Letter) {
    match c {
        ref name @ (Letter::B(_) | Letter::A(_)) => look(name),
        _ => (),
    }
    c = Letter::E;
}

fn outer_call() {
    match fresh() {
        ref name @ (Letter::B(_) | Letter::A(_)) => look(name),
        _ => (),
    }
}

fn call() {
    match fresh() {
        Letter::B(_) | Letter::A(_) => (),
        Letter::D(t) => read(&t),
        _ => (),
    }
}

fn temporary() {
    if let Letter::C | Letter::A(_) = fresh() {
        number(3);
    }
}

fn refutable(mut c: Letter) {
    if let Letter::C | Letter::E = &c {
        c = Letter::A(String::new());
    }
}

fn borrowing(c: Letter) {
    if let name @ (Letter::C | Letter::E) = &c {
        look(name);
    }
}

fn single(c: Letter) {
    if let r @ (Letter::C | Letter::A(_)) = c {
        accept(r);
    }
}

fn wildcard(c: Letter) {
    match c {
        Letter::B(s) => post(s),
        Letter::D(_) | _ => (),
    }
}
