const LIMIT: u32 = 17;
macro_rules! definitions { () => { static MADE: u32 = 3; } }
definitions!();
static PRIVATE: u32 = 1; // rustviz: hide
static mut TOTAL: u32 =
    5;
fn main() {
    let x = unsafe { TOTAL } + LIMIT;
    println!("{x}");
}
