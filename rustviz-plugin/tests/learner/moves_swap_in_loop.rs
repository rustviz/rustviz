fn main() {
    let mut current = String::from("start");
    let mut previous = String::new();
    for step in 1..4 {
        previous = current;
        current = format!("step {step}");
        if step == 2 {
            println!("half way after {previous}");
        }
    }
    println!("{previous} -> {current}");
}
