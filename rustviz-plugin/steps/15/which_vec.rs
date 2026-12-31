#![allow(unused)]

use std::vec as start;

fn alias() -> Vec<i32> {
    start![]
}

fn both() -> (Vec<()>, Vec<()>) {
    (std::vec!(), start! {})
}

macro_rules! wrapper {
    () => { std::vec![] }
}

fn indirect() -> Vec<i32> {
    wrapper!()
}

macro_rules! vec {
    () => { Vec::new() }
}

fn namesake() -> Vec<i32> {
    vec![]
}

fn repeat(s: String) -> Vec<String> {
    std::vec![s; 0]
}

fn after() -> Vec<i32> {
    std::vec![]
}
