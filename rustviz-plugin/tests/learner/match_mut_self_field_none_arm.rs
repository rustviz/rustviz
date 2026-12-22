struct Kettle {
    water: Option<u32>,
}

impl Kettle {
    fn pour(&mut self) -> u32 {
        match &mut self.water {
            Some(level) => {
                *level -= 1;
                1
            }
            None => 0,
        }
    }
}

fn main() {
    let mut kettle = Kettle { water: Some(2) };
    println!("{}", kettle.pour());
}
