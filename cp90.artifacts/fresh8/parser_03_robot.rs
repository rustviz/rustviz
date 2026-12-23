enum Command {
    Forward(i32),
    Back(i32),
}

struct Robot {
    position: i32,
}

impl Robot {
    fn run(&mut self, command: &Command) {
        match command {
            Command::Forward(steps) => self.position += steps,
            Command::Back(steps) => self.position -= steps,
        }
    }
}

fn main() {
    let mut robot = Robot { position: 0 };
    let program = vec![Command::Forward(10), Command::Back(3)];
    for command in &program {
        robot.run(command);
    }
    println!(
        "position {} after {} commands",
        robot.position,
        program.len()
    );
}
