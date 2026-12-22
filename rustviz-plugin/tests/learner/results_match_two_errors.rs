use std::fmt;

enum MoveError {
    Wall,
    Unknown(String),
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MoveError::Wall => write!(f, "there is a wall"),
            MoveError::Unknown(word) => write!(f, "don't know {word}"),
        }
    }
}

fn walk(x: i32, word: &str) -> Result<i32, MoveError> {
    if word != "left" {
        return Err(MoveError::Unknown(word.to_string()));
    }
    if x == 0 { Err(MoveError::Wall) } else { Ok(x - 1) }
}

fn main() {
    let step = walk(0, "left");
    let jump = walk(4, "jump");
    if let (Err(first), Err(second)) = (step, jump) {
        println!("{first}, {second}");
    }
}
