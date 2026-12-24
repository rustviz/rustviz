fn short(a: u32, b: u32) -> bool {
    a != 0 && b > 10
}

fn tall(a: u32, b: u32) -> bool {
    a != 0
        && b > 10
}

fn guarded(input: Option<String>) -> usize {
    match input {
        Some(s) if s.is_empty() => s.len(),
        Some(s) => s.capacity(),
        None => 0,
    }
}

fn wrapped(input: Option<String>) -> usize {
    match input {
        Some(s)
            if s.is_empty() =>
        {
            s.len()
        }
        Some(s) => s.capacity(),
        None => 0,
    }
}

fn staying(mut s: String, test: bool) -> String {
    if test { s = String::from("second"); } s
}

fn joined(input: Option<String>, b: bool) {
    let v: String;
    if b { v = String::new(); }
    drop(input);
}

fn main() {}
