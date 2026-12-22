// Two cursors that hand the rest of the list to each other.
struct Node { value: i32, next: Option<Box<Node>> }

fn reverse(list: Option<Box<Node>>) -> Option<Box<Node>> {
    let mut rest = list;
    let mut done = None;
    while let Some(mut node) = rest {
        rest = node.next.take();
        node.next = done;
        done = Some(node);
    }
    done
}
