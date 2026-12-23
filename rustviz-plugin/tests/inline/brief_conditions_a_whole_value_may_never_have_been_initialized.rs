struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn build(pre_init: bool) -> Guard {
    let mut g;
    if pre_init {
        g = Guard(1);
    }
    g = Guard(2);
    g
}
