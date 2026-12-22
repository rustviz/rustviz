struct Timer<F: FnMut(u32)> {
    left: u32,
    on_tick: F,
}
impl<F: FnMut(u32)> Timer<F> {
    fn run(&mut self) {
        while self.left > 0 {
            (self.on_tick)(self.left);
            self.left -= 1;
        }
    }
}

fn main() {
    let mut seen = Vec::new();
    let mut timer = Timer { left: 3, on_tick: |n| seen.push(n) };
    timer.run();
    println!("{} left", timer.left);
    println!("{seen:?}");
}
