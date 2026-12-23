struct Pair<'a> {
    left: &'a str,
    right: &'a str,
}

impl<'a> Pair<'a> {
    fn longest(&self) -> &'a str {
        if self.left.len() > self.right.len() {
            self.left
        } else {
            self.right
        }
    }
    fn mine(&self) -> &str {
        self.left
    }
}

fn main() {
    let a = String::from("pear");
    let b = String::from("fig");
    let pair = Pair { left: &a, right: &b };
    let long = pair.longest();
    drop(pair);
    println!("{long}");
}
