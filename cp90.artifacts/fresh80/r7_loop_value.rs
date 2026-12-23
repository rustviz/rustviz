fn main() {
    let mut size = 1;
    let mut steps = Vec::new();

    let enough = loop {
        steps.push(size);
        if size >= 100 {
            break size;
        }
        size *= 3;
    };

    println!("{} is enough", enough);
    println!("Steps: {:?}", steps);
}
