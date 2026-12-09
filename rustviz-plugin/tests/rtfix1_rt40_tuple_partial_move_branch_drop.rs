fn main() {
    let tup = (String::from("first"), String::from("second"), 7u32);
    let a = tup.0;
    let maybe_b = if take_second() {
        Some(tup.1)
    } else {
        None
    };
    let n = tup.2;
    println!("a={}, b={:?}, n={}", a, maybe_b, n);
}

fn take_second() -> bool {
    true
}
