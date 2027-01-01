#![allow(unused, unreachable_patterns)]
const ONE: u8 = 1;

fn ordinary(n: u8) {
    match n { 0 => (), _ => () }
}

fn guard(n: u8) {
    match n { x if x < 9 => (), _ => () }
}

fn adjacent(n: u8) {
    match n { 0 | 1 => (), _ => () }
}

fn through(n: u8) {
    match n { 2..=9 => (), _ => () }
}

fn same(n: u8) {
    match n { 1 => (), 0x01 => (), _ => () }
}

fn all(b: bool) {
    match b { true => (), false => (), _ => () }
}

fn name(n: u8) {
    match n { ONE => (), _ => () }
}

fn other(n: u8) {
    if let 1 = n {}
}
