// No value of type Foo<()> can exist, but a variable can be declared.
trait Same { type Assoc: ?Sized; }
impl Same for () { type Assoc = Foo<()>; }
struct Foo<T: Same>(T::Assoc);

fn declares() {
    let foo: Foo<()>;
}

fn main() {
    let name = String::from("Ada");
    println!("{name}");
}
