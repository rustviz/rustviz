#[derive(Debug)]
enum ParseError {
    Missing(String),
    BadNumber(std::num::ParseIntError),
}

impl From<std::num::ParseIntError> for ParseError {
    fn from(e: std::num::ParseIntError) -> Self {
        ParseError::BadNumber(e)
    }
}

fn read<'a>(line: &'a str, key: &str) -> Result<(&'a str, i32), ParseError> {
    let (name, rest) = line.split_once('=').ok_or(ParseError::Missing(line.to_owned()))?;
    if name != key {
        return Err(ParseError::Missing(key.to_string()));
    }
    let number: i32 = rest.trim().parse()?;
    Ok((name, number))
}

fn main() {
    let lines = ["width = 3", "height=4", "depth"];
    for (line, key) in lines.iter().zip(["width", "height", "depth"]) {
        match read(line, key) {
            Ok((name, n)) if n > 3 => println!("{name} is large"),
            Ok((name, n)) => println!("{name}: {n}"),
            Err(ParseError::BadNumber(e)) => println!("no number: {e}"),
            Err(e) => println!("{e:?}"),
        }
    }
}
