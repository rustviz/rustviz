fn main() {
    let mut total = 0;
    let names = vec![String::from("Ana"), String::from("Bo")];
    let mut steps: Vec<Box<dyn FnMut(i32) + '_>> = Vec::new();
    steps.push(Box::new(|n| total += n));
    steps.push(Box::new(|n| println!("{} {n}", names[0])));
    for step in steps.iter_mut() {
        step(4);
    }
    drop(steps);
    println!("{total}");
    println!("{}", names.len());
}
