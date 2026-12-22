#[derive(Debug)]
enum PointError {
    Missing,
    BadNumber(String),
}

fn number(part: Option<&str>) -> Result<i32, PointError> {
    let text = part.ok_or(PointError::Missing)?;
    text.parse().map_err(|_| PointError::BadNumber(text.to_string()))
}

fn point(line: &str) -> Result<(i32, i32), PointError> {
    let mut parts = line.split(',');
    let x = number(parts.next())?;
    let y = number(parts.next())?;
    Ok((x, y))
}

fn main() {
    for line in ["3,4", "3", "3,b"] {
        match point(line) {
            Ok((x, y)) => println!("{}", x + y),
            Err(PointError::BadNumber(text)) => println!("not a number: {text}"),
            Err(error) => println!("{error:?}"),
        }
    }
}
