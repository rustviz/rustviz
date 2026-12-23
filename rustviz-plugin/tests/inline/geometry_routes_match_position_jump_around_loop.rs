// combo: labeled_loop + option_box + val_jump: walking Option<Box<Node>> in a labeled loop and breaking with a moved field frees the current Box shell on exit
struct Node {
    val: String,
    next: Option<Box<Node>>,
}

fn find_prefix(mut cur: Option<Box<Node>>, prefix: &str) -> Option<String> {
    'walk: loop {
        let Some(node) = cur else {
            break 'walk None;
        };
        if node.val.starts_with(prefix) {
            break 'walk Some(node.val);
        }
        cur = node.next;
    }
}

fn main() {
    let n = Box::new(Node { val: String::from("ok_1"), next: None });
    let _ = find_prefix(Some(n), "ok");
}
