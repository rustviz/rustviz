use std::num::ParseIntError;

#[derive(Debug)]
enum AgeError {
    Parse(ParseIntError),
    TooOld(u32),
}

fn read_age(text: &str) -> Result<u32, AgeError> {
    let age = text.trim().parse::<u32>().map_err(AgeError::Parse)?;
    if age > 150 {
        return Err(AgeError::TooOld(age));
    }
    Ok(age)
}

fn main() {
    let mut ages = Vec::new();
    for text in [" 41", "x", "900"] {
        match read_age(text) {
            Ok(age) => ages.push(age),
            Err(AgeError::Parse(cause)) => println!("{text}: {cause}"),
            Err(AgeError::TooOld(age)) => println!("{age} is too old"),
        }
    }
    println!("{ages:?}");
}
