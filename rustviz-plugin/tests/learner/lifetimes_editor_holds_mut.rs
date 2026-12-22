struct Editor<'a> {
    text: &'a mut String,
    edits: usize,
}

impl<'a> Editor<'a> {
    fn add(&mut self, word: &str) {
        self.text.push_str(word);
        self.edits += 1;
    }
}

fn main() {
    let mut text = String::from("one");
    let mut editor = Editor { text: &mut text, edits: 0 };
    editor.add(" two");
    editor.add(" three");
    let count = editor.edits;
    text.push('.');
    println!("{} edits: {}", count, text);
}
