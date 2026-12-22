struct Draft {
    text: Option<String>,
}

impl Draft {
    fn add(&mut self, word: &str) {
        self.text = match self.text.take() {
            Some(mut old) => {
                old.push(' ');
                old.push_str(word);
                Some(old)
            }
            None => Some(word.to_string()),
        };
    }
}

fn main() {
    let mut draft = Draft { text: None };
    draft.add("dear");
    draft.add("friend");
    println!("{:?}", draft.text);
}
