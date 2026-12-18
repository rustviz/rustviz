static mut A: u32 = 0;
static mut B: u32 = 0;
static mut C: u32 = 0;
fn main() {
    unsafe {
        A = 5; B = 7;
        C += A;
        A = 1; A = 2;
    }
}
