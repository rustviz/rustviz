// Fixed error[E0506]: cannot assign to `self.name` because it is borrowed
struct Boat {
    name: String,
    renamed: u32,
}

impl Boat {
    fn rename(&mut self, name: &str) -> bool {
        if name == self.name {
            return false;
        }
        let old = std::mem::replace(&mut self.name, name.to_string());
        self.renamed += 1;
        println!("{old} is now {}", self.name);
        true
    }
}

fn main() {
    let mut boat = Boat { name: String::from("Swan"), renamed: 0 };
    let first = boat.rename("Swan");
    let second = boat.rename("Gull");
    println!("{first} {second} {}", boat.renamed);
}
