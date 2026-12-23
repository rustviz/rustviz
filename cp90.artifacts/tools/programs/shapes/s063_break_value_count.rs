fn main() {
    let mut steps = Vec::new();
    let mut number = 27;
    let last = loop {
        steps.push(number);
        if number < 5 {
            break number;
        }
        number /= 2;
    };
    println!("{last} after {steps:?}");
}
