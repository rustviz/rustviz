fn main() {
    let mut steps = vec!["left", "right", "jump"];
    let backwards = true;
    let walk: Box<dyn Iterator<Item = &&str>> = if backwards {
        Box::new(steps.iter().rev())
    } else {
        Box::new(steps.iter())
    };
    for (number, step) in walk.enumerate() {
        println!("{number}: {step}");
    }
    steps.pop();
    println!("{steps:?}");
}
