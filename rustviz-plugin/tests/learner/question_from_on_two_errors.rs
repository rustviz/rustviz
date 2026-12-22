#[derive(Debug)]
enum LoadError {
    Number(std::num::ParseIntError),
    Negative,
}

impl From<std::num::ParseIntError> for LoadError {
    fn from(error: std::num::ParseIntError) -> Self {
        LoadError::Number(error)
    }
}

fn load(text: &str) -> Result<i32, LoadError> {
    let n: i32 = text.parse()?;
    if n < 0 {
        return Err(LoadError::Negative);
    }
    Ok(n)
}

fn main() {
    for text in ["5", "-1", "x"] {
        println!("{:?}", load(text));
    }
}
