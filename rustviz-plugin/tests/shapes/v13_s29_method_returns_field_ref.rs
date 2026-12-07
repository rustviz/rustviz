// shape: fields: a method returning a reference to a field.
// Found by ver13 (probes/shapes/s29_method_returns_field_ref.rs).
struct Book {
    title: String,
    pages: u32,
}

impl Book {
    fn title(&self) -> &str {
        &self.title
    }
}

fn main() {
    let mut b = Book { title: String::from("Rust"), pages: 300 };
    let t = b.title();
    println!("{t}");
    b.pages += 1;
    println!("{}", b.pages);
}
