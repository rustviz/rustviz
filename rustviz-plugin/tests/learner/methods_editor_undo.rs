struct Editor {
    text: String,
    history: Vec<String>,
}
impl Editor {
    fn write(&mut self, more: &str) -> &mut Self {
        self.history.push(self.text.clone());
        self.text.push_str(more);
        self
    }
    fn undo(&mut self) -> bool {
        if let Some(old) = self.history.pop() {
            self.text = old;
            true
        } else {
            false
        }
    }
}
fn main() {
    let mut editor = Editor { text: String::new(), history: Vec::new() };
    editor.write("one").write(" two");
    while editor.text.len() > 3 {
        if !editor.undo() {
            break;
        }
    }
    println!("{}", editor.text);
}
