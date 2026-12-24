// Two public types have the same last path component. The signatures
// must distinguish the two Packets. "a holds a Packet" is a noun,
// while "Vec<first::Packet> isn’t Copy" must preserve the type path.
mod first { pub struct Packet; }
mod second { pub struct Packet; }
fn main() {
    let a = first::Packet;
    let x = vec![a];
    let y = vec![second::Packet];
    let _ = (x, y);
}
