enum Step {
    Add(i32),
    Undo,
    Clear,
}

fn apply(numbers: &mut Vec<i32>, step: Step) {
    match step {
        Step::Add(number) => numbers.push(number),
        Step::Undo => {
            numbers.pop();
        }
        Step::Clear => numbers.clear(),
    }
    println!("{numbers:?}");
}
