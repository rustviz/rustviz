struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run(early: bool) -> u8 {
    let g = Guard(1);
    let n = 'blk: {
        let g = Guard(2);
        if early {
            break 'blk g.0;
        }
        g.0 + 1
    };
    n + g.0
}
