trait Describe {
    fn describe(&self) -> String;
}
struct Cat {
    name: String,
}
struct Cage<P> {
    pet: P,
    visits: u32,
}
impl Describe for Cat {
    fn describe(&self) -> String {
        format!("cat {}", self.name)
    }
}
impl<P: Describe> Cage<P> {
    fn visit(&mut self) -> &P {
        self.visits += 1;
        &self.pet
    }
    fn release(self) -> P {
        self.pet
    }
}
fn main() {
    let mut cage = Cage { pet: Cat { name: String::from("Mio") }, visits: 0 };
    let seen = cage.visit().describe();
    let cat = if cage.visits > 0 { cage.release() } else { return };
    println!("{seen} {}", cat.name);
}
