fn main() {
    let mut pair = (String::from("left"), String::from("right"));
    let ready = pair.0.len() < pair.1.len();
    if ready {
        let held = pair.0;
        pair.0 = pair.1;
        pair.1 = held;
    }
    println!("{} {}", pair.0, pair.1);
    let (first, _) = pair;
    println!("{first}");
}
