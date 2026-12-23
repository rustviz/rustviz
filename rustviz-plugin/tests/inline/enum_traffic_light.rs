#[derive(Debug, Clone, Copy)]
enum Light {
    Red,
    Yellow,
    Green,
}

impl Light {
    fn next(self) -> Light {
        match self {
            Light::Red => Light::Green,
            Light::Green => Light::Yellow,
            Light::Yellow => Light::Red,
        }
    }

    fn seconds(&self) -> u32 {
        match self {
            Light::Red => 30,
            Light::Yellow => 5,
            Light::Green => 25,
        }
    }
}

fn main() {
    let mut light = Light::Red;
    let mut total = 0;
    for _ in 0..4 {
        total += light.seconds();
        println!("{:?} for {} seconds", light, light.seconds());
        light = light.next();
    }
    println!("{} seconds in total", total);
}
