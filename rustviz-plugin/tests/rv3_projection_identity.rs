// A single-field variant's field is its payload. Only the following tuple
// projection selects a field *of* that payload; a multi-field variant keeps
// its own field index. These calls keep every projection in MIR.
enum Packet { One((String, i32)), Many(String, String) }
fn one() -> Packet { Packet::One((String::from("one"), 1)) }
fn many() -> Packet { Packet::Many(String::from("left"), String::from("right")) }
fn nested() -> Option<Result<(String, i32), ()>> { Some(Ok((String::from("nested"), 2))) }
fn main() {
    if let Packet::One((text, number)) = one() {
        println!("{} {}", text, number);
    }
    if let Packet::Many(left, right) = many() {
        println!("{} {}", left, right);
    }
    if let Some(Ok((text, number))) = nested() {
        println!("{} {}", text, number);
    }
}
