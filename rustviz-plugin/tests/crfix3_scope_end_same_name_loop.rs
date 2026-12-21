// CR24: a block's g and a loop's g share a name. Only the loop's g is
// dropped at the end of each pass; the block's g goes out of scope once, at
// its block's end. Whether a dot says "each pass" is decided from the dot's
// own local, not from every local the column's name covers.
fn main() {
    {
        let g = String::from("block");
        println!("{}", g);
    }
    for _ in 0..2 {
        let g = String::from("loop");
        println!("{}", g);
    }
}
