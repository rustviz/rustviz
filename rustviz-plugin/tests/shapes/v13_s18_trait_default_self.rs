// shape: traits: a trait default method taking &self.
// Found by ver13 (probes/shapes/s18_trait_default_self.rs); class CR17.
trait Describe {
    fn name(&self) -> String;
    fn describe(&self) -> String {
        let n = self.name();
        format!("<{n}>")
    }
}

struct Dog {
    name: String,
}

impl Describe for Dog {
    fn name(&self) -> String {
        self.name.clone()
    }
}

fn main() {
    let d = Dog { name: String::from("rex") };
    let s = d.describe();
    println!("{s} {}", d.name);
}
