fn main() {
    let command = String::from("volume 7");
    let mut volume = 3;
    match command.split_once(' ') {
        Some(("volume", rest)) if let Ok(level) = rest.parse::<i32>() => {
            volume = level;
        }
        Some((other, _)) => println!("unknown command {other}"),
        None => println!("incomplete: {command}"),
    }
    println!("{volume} after {command}");
}
