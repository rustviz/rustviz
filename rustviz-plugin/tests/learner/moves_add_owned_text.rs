use std::ops::Add;
struct Text(String);
impl Add<&str> for Text {
    type Output = Text;
    fn add(mut self, rhs: &str) -> Text {
        self.0.push_str(rhs);
        self
    }
}
impl Add for Text {
    type Output = Text;
    fn add(self, rhs: Text) -> Text {
        Text(self.0 + &rhs.0)
    }
}
fn main() {
    let hello = Text(String::from("hello"));
    let world = Text(String::from("world"));
    let greeting = hello + ", " + world;
    let loud = greeting + "!";
    println!("{}", loud.0);
}
