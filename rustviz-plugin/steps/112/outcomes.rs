#![allow(unused)]

use std::result::Result as Outcome;

struct Result(String);
struct Failure(String);

fn choose(ready: bool, title: String, why: String) -> Outcome<String, Failure> {
    if ready {
        Ok(title)
    } else {
        Err(Failure(why))
    }
}

fn both(mut number: Outcome<u8, String>, n: u8, title: String) {
    number = Ok(n);
    number = Err(title);
}

fn distinction(mine: Result, theirs: Outcome<Result, Failure>) {
    let pair = (mine, theirs);
}

fn nested(word: Outcome<Outcome<Option<Failure>, String>, Vec<Outcome<String, Failure>>>) {
    let saved = word;
}

fn values(input: Outcome<u32, u8>) {
    let first = input;
    let second = input;
}

fn needs_a_holder(x: Outcome<i32, &String>) {
    let copy = x;
}
