pub enum Packet { End, Bytes(Vec<u8>) }
pub fn held(p: Packet) -> usize {
    let Packet::Bytes(s) = &p else { return 0; };
    s.len()
}
