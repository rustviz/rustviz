// #2023 sibling: an owning walk with `take()`. Before the fix the plugin ran
// for minutes and used ~10 GB (the same unbounded call/reference walk).
struct Node { val: i32, next: Option<Box<Node>> }
fn sum(mut head: Option<Box<Node>>) -> i32 {
    let mut total = 0;
    let mut cur = head.take();
    while let Some(mut n) = cur {
        total += n.val;
        cur = n.next.take();
    }
    total
}
