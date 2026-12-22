#[derive(Debug)]
enum StepError {
    Unknown(String),
}

fn step(position: i32, word: &str) -> Result<i32, StepError> {
    match word {
        "up" => Ok(position + 1),
        "down" => Ok(position - 1),
        other => Err(StepError::Unknown(other.to_owned())),
    }
}

fn walk(route: &str) -> Result<i32, StepError> {
    let mut position = 0;
    for word in route.split(' ') {
        position = step(position, word)?;
    }
    Ok(position)
}

fn main() {
    let route = String::from("up up left");
    let end = walk(&route).unwrap_or_else(|err| {
        println!("{err:?} in {route}");
        0
    });
    println!("{end}");
}
