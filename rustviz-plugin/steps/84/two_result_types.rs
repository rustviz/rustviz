#![allow(unused)]

struct Result(u32);

fn number(text: &str) -> std::result::Result<u32, std::num::ParseIntError> {
    text.parse()
}

fn two_names(text: &str, code: Result) {
    let amount = number(text);
    let other = code;
    println!("{amount:?}");
}
