enum Light {
    Off,
    On(u32),
}

struct Lamp {
    light: Light,
}

impl Lamp {
    fn press(&mut self) {
        match &mut self.light {
            Light::Off => self.light = Light::On(1),
            Light::On(level) => {
                *level += 1;
                if *level > 3 {
                    self.light = Light::Off;
                }
            }
        }
    }
}

fn main() {
    let mut lamp = Lamp { light: Light::Off };
    lamp.press();
    lamp.press();
}
