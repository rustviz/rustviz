#[derive(Debug, Clone, Copy, PartialEq)]
enum Light {
    Red,
    Green,
    Yellow,
}

impl Light {
    fn next(self) -> Light {
        match self {
            Light::Red => Light::Green,
            Light::Green => Light::Yellow,
            Light::Yellow => Light::Red,
        }
    }
}

struct Crossing {
    light: Light,
    log: Vec<Light>,
}

fn step(mut crossing: Crossing) -> Crossing {
    let old = crossing.light;
    crossing.light = old.next();
    crossing.log.push(old);
    crossing
}

fn main() {
    let mut crossing = Crossing { light: Light::Red, log: vec![] };
    for _ in 0..4 {
        crossing = step(crossing);
    }
    let Crossing { light, log } = &crossing;
    println!("{light:?} after {log:?}");
    let reds = crossing.log.iter().filter(|l| **l == Light::Red).count();
    println!("{reds}");
}
