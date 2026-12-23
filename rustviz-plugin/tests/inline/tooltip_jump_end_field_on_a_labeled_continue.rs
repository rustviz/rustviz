// One guard in each loop.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run() {
    'outer: for i in 0..2u8 {
        let _g_outer = Guard(i);
        for j in 0..2u8 {
            let _g_inner = Guard(j);
            if j == 0 {
                continue 'outer;
            }
        }
    }
}

fn main() {
    run();
}
