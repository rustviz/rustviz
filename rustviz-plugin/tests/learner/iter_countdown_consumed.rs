struct Countdown {
    left: u32,
}
impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        Some(self.left + 1)
    }
}
fn main() {
    let mut launch = Countdown { left: 5 };
    let first = launch.next();
    println!("{first:?}");
    for n in launch {
        if n == 2 {
            break;
        }
        println!("{n}");
    }
    let total: u32 = Countdown { left: 3 }.sum();
    println!("{total}");
}
