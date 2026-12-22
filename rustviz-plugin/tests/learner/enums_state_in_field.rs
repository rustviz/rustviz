enum Light {
    Red,
    Green { cars: u32 },
}
struct Crossing {
    light: Light,
    seen: u32,
}
impl Crossing {
    fn tick(&mut self) {
        self.light = match self.light {
            Light::Red => Light::Green { cars: 0 },
            Light::Green { cars } => {
                self.seen += cars;
                Light::Red
            }
        };
    }
    fn car(&mut self) {
        if let Light::Green { cars } = &mut self.light {
            *cars += 1;
        }
    }
}
fn main() {
    let mut main_street = Crossing { light: Light::Red, seen: 0 };
    main_street.tick();
    main_street.car();
    main_street.tick();
    println!("{}", main_street.seen);
}
