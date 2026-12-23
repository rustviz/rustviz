// combo: user_enum + let_chain: in if let A(x) = e1 && let B(y) = e2, e1 is already moved if e2 fails so e1 is unusable in else
enum Boxed {
    Text(String),
    Empty,
}

fn pair_len(first: Boxed, second: Boxed) -> usize {
    if let Boxed::Text(a) = first && let Boxed::Text(b) = second {
        a.len() + b.len()
    } else {
        match second {
            Boxed::Text(s) => s.len(),
            Boxed::Empty => 0,
        }
    }
}

fn main() {
    let _ = pair_len(Boxed::Text(String::from("hi")), Boxed::Empty);
}
