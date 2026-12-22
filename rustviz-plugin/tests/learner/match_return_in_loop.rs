enum Step {
    Go(u32),
    Say(String),
    Stop,
}
fn run(steps: Vec<Step>) -> u32 {
    let mut distance = 0;
    for step in steps {
        match step {
            Step::Go(meters) => distance += meters,
            Step::Say(text) => println!("{text}"),
            Step::Stop => return distance,
        }
    }
    println!("ran out of steps");
    distance
}
fn main() {
    let steps = vec![Step::Go(3), Step::Say(String::from("hey")), Step::Stop];
    println!("{}", run(steps));
}
