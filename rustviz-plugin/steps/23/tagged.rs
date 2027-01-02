#![allow(unused)]

fn fallback(x: Option<String>, y: Option<String>) -> Option<String> {
    let picked = match y {
        None => x,
        _ => y,
    };
    picked
}

fn unpack(input: Option<String>) {
    if let Some(text) = input {}
}

fn split(input: Option<String>) {
    match input {
        Some(text) => (),
        None => (),
    }
}

fn final_choice(c: bool, a: String, b: String) -> String {
    if c { a } else { b }
}
