fn pass<'a>(a: &'a String, _: &String) -> &'a String { a }
fn inspect(_: &String) {}
fn main() {
    inspect(pass(&String::from("a"), &String::from("b")));
}
