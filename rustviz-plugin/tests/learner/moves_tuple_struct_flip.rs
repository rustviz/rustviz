struct Pair(String, String);
impl Pair {
    fn flip(self) -> Pair {
        let Pair(a, b) = self;
        Pair(b, a)
    }
    fn first_mut(&mut self) -> &mut String {
        &mut self.0
    }
}
fn main() {
    let mut words = Pair(String::from("left"), String::from("right"));
    let first = words.first_mut();
    first.insert(0, '<');
    let flipped = words.flip();
    let kept = flipped.0;
    if kept.len() > 4 {
        println!("long {kept}");
    }
    println!("{}", flipped.1);
}
