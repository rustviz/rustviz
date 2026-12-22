#[derive(Debug)]
enum Light {
    Red,
    Green,
    Broken(String),
}
impl Light {
    fn advance(&mut self) {
        match self {
            Light::Red => *self = Light::Green,
            Light::Green => *self = Light::Red,
            Light::Broken(why) => why.push('!'),
        }
    }
}
fn main() {
    let mut light = Light::Red;
    light.advance();
    println!("{:?}", light);
    light = Light::Broken(String::from("no power"));
    light.advance();
    println!("{:?}", light);
}
