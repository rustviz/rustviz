enum Light {
    Off,
    On { color: String },
}
struct Lamp {
    light: Light,
}
impl Lamp {
    fn press(&mut self) -> Option<String> {
        match std::mem::replace(&mut self.light, Light::Off) {
            Light::On { color } => Some(color),
            Light::Off => {
                self.light = Light::On { color: String::from("red") };
                None
            }
        }
    }
}
fn main() {
    let mut lamp = Lamp { light: Light::Off };
    println!("{:?}", lamp.press());
    println!("{:?}", lamp.press());
}
