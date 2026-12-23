struct Robot {
    x: i32,
    y: i32,
    log: Vec<String>,
}

fn apply(robot: &mut Robot, moves: &str) -> Result<usize, char> {
    let mut done = 0;
    for step in moves.chars() {
        match step {
            'U' => robot.y += 1,
            'D' => robot.y -= 1,
            'L' => robot.x -= 1,
            'R' => robot.x += 1,
            unknown => return Err(unknown),
        }
        done += 1;
    }
    robot.log.push(moves.to_string());
    Ok(done)
}

fn main() {
    let mut robot = Robot { x: 0, y: 0, log: Vec::new() };
    let plan = String::from("UURX");
    match apply(&mut robot, &plan) {
        Ok(steps) => println!("Did {} steps of {}", steps, plan),
        Err(symbol) => println!("Unknown move {} in {}", symbol, plan),
    }
    println!("At ({}, {}), log: {:?}", robot.x, robot.y, robot.log);
}
