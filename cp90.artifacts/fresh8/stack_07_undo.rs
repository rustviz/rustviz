struct Editor {
    text: String,
    history: Vec<String>,
}

impl Editor {
    fn write(&mut self, more: &str) {
        self.history.push(self.text.clone());
        self.text.push_str(more);
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.text = previous;
        } else {
            println!("nothing to undo");
        }
    }
}

fn main() {
    let mut editor = Editor {
        text: String::new(),
        history: Vec::new(),
    };
    editor.write("Hello");
    editor.write(", world");
    println!("{}", editor.text);
    editor.undo();
    println!("{}", editor.text);
}
