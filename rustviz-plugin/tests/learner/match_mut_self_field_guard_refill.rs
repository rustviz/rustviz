struct Kettle {
    water: Option<u32>,
}

impl Kettle {
    fn pour(&mut self) -> u32 {
        match &mut self.water {
            Some(level) if *level > 1 => {
                *level -= 1;
                1
            }
            Some(_) => {
                self.water = None;
                1
            }
            None => 0,
        }
    }
}

fn main() {
    let mut kettle = Kettle { water: Some(2) };
    println!("{} {}", kettle.pour(), kettle.pour());
    println!("{:?}", kettle.water);
}
