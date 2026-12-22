struct Noisy(String);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Pair {
    left: Noisy,
    right: Noisy,
}

fn main() {
    let first = Noisy(String::from("first"));
    let pair = Pair {
        left: Noisy(String::from("left")),
        right: Noisy(String::from("right")),
    };
    let Pair { left, .. } = pair;
    println!("{} {}", first.0, left.0);
}
