fn double(text: &str) -> Option<i32> {
    let Ok(n) = text.parse::<i32>() else {
        println!("not a number: {text}");
        return None;
    };
    let twice = n * 2;
    Some(twice)
}
fn main() {
    let good = double("21");
    let bad = double("x");
    println!("{good:?} {bad:?}");
}
