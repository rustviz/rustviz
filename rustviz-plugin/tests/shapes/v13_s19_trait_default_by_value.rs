// shape: traits: a trait default method taking self by value on a Box<dyn>.
// Found by ver13 (probes/shapes/s19_trait_default_by_value.rs); class CR17.
trait Wrap: Sized {
    fn into_label(self) -> String;
    fn boxed(self) -> Box<String> {
        let label = self.into_label();
        Box::new(label)
    }
}

struct Tag(String);

impl Wrap for Tag {
    fn into_label(self) -> String {
        self.0
    }
}

fn main() {
    let t = Tag(String::from("x"));
    let b = t.boxed();
    println!("{b}");
}
