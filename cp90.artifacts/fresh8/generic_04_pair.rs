#[derive(Debug)]
struct Pair<T> {
    left: T,
    right: T,
}

impl<T: PartialOrd> Pair<T> {
    fn swap(self) -> Pair<T> {
        Pair {
            left: self.right,
            right: self.left,
        }
    }

    fn sorted(self) -> Pair<T> {
        if self.left > self.right {
            self.swap()
        } else {
            self
        }
    }
}

fn main() {
    let left = String::from("pear");
    let right = String::from("fig");
    let pair = Pair { left, right };
    let pair = pair.sorted();
    println!("{:?}", pair);

    let numbers = Pair { left: 1, right: 2 };
    let swapped = numbers.swap();
    println!("{} {}", swapped.left, swapped.right);
}
