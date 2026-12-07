// shape: option juggling: mem::take / mem::replace through &mut self with ?.
// Found by ver13b (probes/fresh/f13_mem_take_field.rs).
struct Editor {
    buffer: String,
    history: Vec<String>,
}
impl Editor {
    fn commit(&mut self) {
        let text = std::mem::take(&mut self.buffer);
        self.history.push(text);
    }
    fn swap_last(&mut self, new: String) -> Option<String> {
        let last = self.history.last_mut()?;
        Some(std::mem::replace(last, new))
    }
}
fn main() {
    let mut e = Editor { buffer: String::from("hi"), history: Vec::new() };
    e.commit();
    let old = e.swap_last(String::from("bye"));
    println!("{:?} {:?} {:?}", old, e.history, e.buffer);
}
