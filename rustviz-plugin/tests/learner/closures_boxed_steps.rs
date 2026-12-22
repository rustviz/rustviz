fn main() {
    let factor = 3;
    let mut steps: Vec<Box<dyn Fn(i32) -> i32>> = Vec::new();
    steps.push(Box::new(|x| x + 1));
    steps.push(Box::new(move |x| x * factor));
    let mut value = 2;
    for step in &steps {
        value = step(value);
        if value > 100 {
            break;
        }
    }
    println!("{value} after {}", steps.len());
}
