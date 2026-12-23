#[derive(Debug)]
enum Edit {
    Insert(String),
    Clear { old: String },
}

struct Editor {
    text: String,
    edits: Vec<Edit>,
}

impl Editor {
    fn insert(&mut self, s: &str) -> &mut Self {
        self.text.push_str(s);
        self.edits.push(Edit::Insert(s.to_string()));
        self
    }

    fn clear(&mut self) {
        let old = std::mem::take(&mut self.text);
        self.edits.push(Edit::Clear { old });
    }

    fn undo(&mut self) -> Option<Edit> {
        let edit = self.edits.pop()?;
        match &edit {
            Edit::Insert(s) => {
                let keep = self.text.len() - s.len();
                self.text.truncate(keep);
            }
            Edit::Clear { old } => self.text = old.clone(),
        }
        Some(edit)
    }
}

fn main() {
    let mut editor = Editor { text: String::new(), edits: vec![] };
    editor.insert("Hello").insert(", world");
    editor.clear();
    while let Some(edit) = editor.undo() {
        println!("{:?} -> {}", edit, editor.text);
    }
}
