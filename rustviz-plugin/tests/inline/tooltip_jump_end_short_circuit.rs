// A loop exit during this iteration.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run() {
    'outer: for i in 0..2u8 {
        let _g_outer = Guard(i);
        for j in 0..2u8 {
            let _g_inner = Guard(10 + j);
            if i == 0 && j == 1 {
                break 'outer;
            }
        }
    }
}

fn main() {
    run();
}
