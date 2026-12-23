use std::ops::Deref;
struct Pair { data: (String, String) }
impl Deref for Pair {
    type Target = (String, String);
    fn deref(&self) -> &Self::Target { &self.data }
}
fn length(pair: &Pair) -> usize {
    pair.1.len()
}
