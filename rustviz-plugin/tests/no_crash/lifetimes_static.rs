// Each annotation makes its lifetimes hold in the whole function: too many
// relations for rustc's engine, though the function is short.
fn main() {
    let a: &'static u8 = &u8::MAX;
    let b: &'static u8 = &u8::MIN;
    let c: &'static str = "c";
    let d: &'static str = "d";
    let e: &'static u16 = &u16::MAX;
    let f: &'static u16 = &u16::MIN;
    println!("{a} {b} {c} {d} {e} {f}");
}
