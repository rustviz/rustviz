struct Pair<T> {
    a: T,
    b: T,
}

impl<T: PartialOrd> Pair<T> {
    fn sorted(self) -> Pair<T> {
        if self.a <= self.b {
            return self;
        }
        Pair { a: self.b, b: self.a }
    }
}

fn main() {
    let pair = Pair { a: String::from("z"), b: String::from("m") };
    let sorted = pair.sorted();
    let Pair { a, b } = sorted;
    println!("{} {}", a, b);
}
