const HIDDEN: usize = 0; // rustviz: hide
fn run(c: bool, o: Option<u8>, p: Option<u8>) -> Option<u8> {
    if c && o? > 0 { return Some(0); }
    let _x = p?;
    p?;
    Some(1)
}
fn main() {}
