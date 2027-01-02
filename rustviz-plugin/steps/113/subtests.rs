#![allow(unused)]

fn test(n: Option<u8>) {
    if let Some(3) = n {}
}

fn named(n: Option<u8>) {
    match n {
        Some(k @ 3) => (),
        _ => (),
    }
}

fn next(n: Option<u8>) {
    if let Some(k) = n {}
}
