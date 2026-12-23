enum Light {
    Off,
    On(u8),
}

impl Light {
    fn toggle(&mut self) {
        *self = match self {
            Light::Off => Light::On(100),
            Light::On(_) => Light::Off,
        };
    }

    fn describe(&self) -> String {
        match self {
            Light::Off => String::from("off"),
            Light::On(level) => format!("on at {}%", level),
        }
    }
}

fn main() {
    let mut lamp = Light::Off;
    println!("The lamp is {}", lamp.describe());
    lamp.toggle();
    println!("The lamp is {}", lamp.describe());
}
