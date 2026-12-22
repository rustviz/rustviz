struct Countdown<'a> {
    labels: &'a [String],
    left: usize,
}
impl<'a> Iterator for Countdown<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        Some(&self.labels[self.left])
    }
}

fn main() {
    let labels = vec![String::from("go"), String::from("set")];
    let mut countdown = Countdown { labels: &labels, left: 2 };
    let start = countdown.next();
    println!("{start:?}");
    for label in countdown {
        println!("{label}");
    }
}
