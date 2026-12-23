enum Command {
    Forward(i32),
    Turn(i32),
    Say(String),
    Stop,
}

fn main() {
    let commands = vec![
        Command::Forward(10),
        Command::Turn(90),
        Command::Say(String::from("almost there")),
        Command::Forward(5),
        Command::Stop,
    ];
    let mut distance = 0;
    let mut angle = 0;

    for command in commands {
        match command {
            Command::Forward(steps) => distance += steps,
            Command::Turn(degrees) => angle = (angle + degrees) % 360,
            Command::Say(text) => println!("Turtle says: {}", text),
            Command::Stop => break,
        }
    }

    println!("Moved {} steps, facing {} degrees", distance, angle);
}
