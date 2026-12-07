// shape: smart pointers: a Vec<Box<dyn Trait>> built and iterated.
// Found by ver13 (probes/shapes/s34_box_dyn_vec.rs).
trait Speak {
    fn speak(&self) -> String;
}

struct Cat;
struct Dog(String);

impl Speak for Cat {
    fn speak(&self) -> String {
        String::from("meow")
    }
}

impl Speak for Dog {
    fn speak(&self) -> String {
        self.0.clone()
    }
}

fn main() {
    let name = String::from("woof");
    let animals: Vec<Box<dyn Speak>> = vec![Box::new(Cat), Box::new(Dog(name))];
    for a in animals.iter() {
        println!("{}", a.speak());
    }
}
