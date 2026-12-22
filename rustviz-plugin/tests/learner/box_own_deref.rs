use std::ops::Deref;
struct MyBox<T>(T);
impl<T> Deref for MyBox<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T> MyBox<T> {
    fn unwrap(self) -> T {
        self.0
    }
}
fn shout(text: &str) -> String {
    text.to_uppercase()
}
fn main() {
    let gift = MyBox(String::from("socks"));
    let number = MyBox(7);
    let loud = shout(&gift);
    let copy = *number;
    let inside = gift.unwrap();
    println!("{loud} {copy} {inside}");
}
