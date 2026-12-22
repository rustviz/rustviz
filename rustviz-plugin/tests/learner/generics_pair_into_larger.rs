use std::fmt::Display;
struct Pair<T> {
    left: T,
    right: T,
}
impl<T> Pair<T>
where
    T: Display + PartialOrd,
{
    fn into_larger(self) -> T {
        if self.left > self.right { self.left } else { self.right }
    }
    fn swap(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
    }
}
fn main() {
    let mut names = Pair { left: String::from("bo"), right: String::from("al") };
    names.swap();
    println!("{} {}", names.left, names.right);
    let larger = names.into_larger();
    let numbers = Pair { left: 3, right: 9 };
    println!("{larger} {}", numbers.into_larger());
}
