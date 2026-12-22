#[derive(Debug)]
struct MyError(String);
impl From<std::num::ParseIntError> for MyError {
    fn from(e: std::num::ParseIntError) -> Self {
        MyError(e.to_string())
    }
}
fn load(text: String) -> Result<i32, MyError> {
    let n: i32 = text.trim().parse()?;
    println!("read {text}");
    Ok(n + 1)
}
fn main() {
    println!("{:?}", load(String::from(" 41 ")));
    println!("{:?}", load(String::from("??")));
}
