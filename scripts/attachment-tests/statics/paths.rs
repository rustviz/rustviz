static mut SCORE: usize = 2;
static PRIMES: [i32; 3] = [2, 3, 5];
fn update(flag: bool, delta: usize) -> usize {
    if flag {
        unsafe { SCORE += delta; }
    } else {
        unsafe { SCORE = 0; }
    }
    let mut it = PRIMES.iter();
    it.next();
    PRIMES.len()
}
fn main() { update(true, 4); }
