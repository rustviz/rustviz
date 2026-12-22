#[derive(Debug)]
enum ConfigError {
    BadNumber(std::num::ParseIntError),
    Missing(String),
}
impl From<std::num::ParseIntError> for ConfigError {
    fn from(e: std::num::ParseIntError) -> Self {
        ConfigError::BadNumber(e)
    }
}
struct Size(u32, u32);
fn parse_size(text: &str) -> Result<Size, ConfigError> {
    let Some((w, h)) = text.split_once('x') else {
        return Err(ConfigError::Missing(text.to_string()));
    };
    let width = w.parse()?;
    let height = h.parse()?;
    Ok(Size(width, height))
}
fn main() {
    for text in ["3x4", "3", "3xb"] {
        match parse_size(text) {
            Ok(Size(w, h)) => println!("{}", w * h),
            Err(e) => println!("{e:?}"),
        }
    }
}
