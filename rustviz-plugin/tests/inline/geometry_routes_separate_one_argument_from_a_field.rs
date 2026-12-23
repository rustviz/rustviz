// combo: option_box + let_else + reinit_field: extracting Option<Box<Node>> with let-else leaves the container partially moved until reassigned
struct Node {
    val: String,
    next: Option<Box<Node>>,
}

struct Stack {
    top: Option<Box<Node>>,
    count: usize,
}

fn pop(mut st: Stack) -> (Option<String>, Stack) {
    let Some(node) = st.top else {
        return (None, st);
    };
    st.top = node.next;
    st.count = st.count.saturating_sub(1);
    (Some(node.val), st)
}

fn main() {
    let n = Box::new(Node { val: String::from("top"), next: None });
    let _ = pop(Stack { top: Some(n), count: 1 });
}
