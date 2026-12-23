// A continue drops both loop locals.
struct Guard(usize);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn scan() {
    for i in 0..3 {
        let _first = Guard(i);
        let _second = Guard(i + 10);
        if i == 1 {
            continue;
        }
        let _third = Guard(i + 20);
    }
}
