enum Mode {
    Start,
    Work { task: String, left: u32 },
    Done(String),
}
fn main() {
    let mut mode = Mode::Start;
    let result = loop {
        mode = match mode {
            Mode::Start => Mode::Work { task: String::from("dig"), left: 2 },
            Mode::Work { task, left: 0 } => Mode::Done(task),
            Mode::Work { task, left } => Mode::Work { task, left: left - 1 },
            Mode::Done(task) => break task,
        };
    };
    println!("finished {result}");
}
