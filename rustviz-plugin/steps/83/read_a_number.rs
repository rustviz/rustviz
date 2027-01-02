#![allow(unused)]

fn say(word: &str) {
    println!("{word}");
}

fn announce(n: u8) {
    say(match n {
        0 => "none",
        1 => "one",
        _ => "many",
    });
}

fn again(first: bool) {
    say(if first { "go" } else { "go" });
}
