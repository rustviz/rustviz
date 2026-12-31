#![allow(unused)]
fn take(s: Option<String>) {}

fn inspect(s: Option<String>) {
    match s {
        None => (),
        _ => (),
    }
    take(s);
}

fn remaining(s: Option<String>, t: Option<String>) {
    match s {
        None => take(t),
        _ => take(s),
    }
    ()
}

fn inspect_twice(mut s: Option<String>) {
    match s { None => (), _ => () }
    match s { None => (), _ => () }
    ()
}
