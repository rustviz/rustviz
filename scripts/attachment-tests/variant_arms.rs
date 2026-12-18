enum Message {
    Text(String),
    Pair(String, String),
}
enum Tree {
    Split { left: String, right: String },
    Leaf(char),
}
fn take(tree: Tree, go: bool) -> String {
    match tree {
        Tree::Split { left, .. } if go => left,
        Tree::Split { right, .. } => right,
        Tree::Leaf(c) => c.to_string(),
    }
}
fn send(packet: Message) {
    match packet {
        Message::Text(item) if !item.is_empty() => drop(item),
        Message::Pair(item, _) => drop(item),
        _ => (),
    }
}
fn partial(s: Option<String>, go: bool) {
    if go {
        if let Some(t) = s {
            drop(t);
        }
    }
    println!("{}", go);
}
fn main() {
    let text = take(Tree::Split { left: String::new(), right: String::new() }, true);
    send(Message::Text(text));
    partial(Some(String::new()), false);
}
