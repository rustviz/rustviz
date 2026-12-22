struct Editor<'a> {
    text: &'a mut String,
    edits: usize,
}

fn main() {
    let mut text = String::from("a");
    let editor = Editor { text: &mut text, edits: 1 };
    editor.text.push('b');
    let count = editor.edits;
    text.push('.');
    println!("{} {}", text, count);
}
