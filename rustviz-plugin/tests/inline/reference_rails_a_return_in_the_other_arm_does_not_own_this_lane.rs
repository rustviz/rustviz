enum Buffer { Text(String), Empty }
impl Buffer {
    fn as_text(&mut self) -> &str {
        match self {
            Buffer::Text(s) => s.as_str(),
            Buffer::Empty => unreachable!(),
        }
    }
}
