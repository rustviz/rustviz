use std::ops::{Deref, DerefMut};
struct Names {
    list: Vec<String>,
    changes: usize,
}
impl Deref for Names {
    type Target = Vec<String>;
    fn deref(&self) -> &Self::Target {
        &self.list
    }
}
impl DerefMut for Names {
    fn deref_mut(&mut self) -> &mut Vec<String> {
        self.changes += 1;
        &mut self.list
    }
}
fn main() {
    let mut names = Names { list: vec![], changes: 0 };
    names.push(String::from("Ana"));
    let count = names.len();
    if let Some(first) = names.first_mut() {
        first.push('!');
    }
    println!("{count} {} {}", names[0], names.changes);
}
