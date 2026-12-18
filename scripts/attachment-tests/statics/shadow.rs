mod one {
    pub static mut ITEM: u32 = 1;
}
mod two {
    pub static mut ITEM: u32 = 2;
}
fn main() {
    unsafe {
        one::ITEM = 10;
        two::ITEM = 30;
    }
    let count = 10;
    println!("{count}");
}
