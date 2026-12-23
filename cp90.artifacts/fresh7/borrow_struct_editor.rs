struct Editor<'a> {
    document: &'a mut String,
    changes: usize,
}

impl<'a> Editor<'a> {
    fn new(document: &'a mut String) -> Editor<'a> {
        Editor { document, changes: 0 }
    }

    fn write(&mut self, text: &str) {
        self.document.push_str(text);
        self.changes += 1;
    }

    fn finish(self) -> usize {
        self.changes
    }
}

fn main() {
    let mut document = String::from("Dear reader");
    let mut editor = Editor::new(&mut document);
    editor.write(",");
    editor.write(" welcome!");
    let changes = editor.finish();

    println!("{}", document);
    println!("{} changes", changes);
}
