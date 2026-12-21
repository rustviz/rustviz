// #2023 sibling: a `for` over an iterator that walks a recursive list
// (rendered before the fix too).
struct Node { val: i32, next: Option<Box<Node>> }
struct Iter<'a> { next: Option<&'a Node> }
impl<'a> Iterator for Iter<'a> {
    type Item = &'a i32;
    fn next(&mut self) -> Option<&'a i32> {
        self.next.map(|n| {
            self.next = n.next.as_deref();
            &n.val
        })
    }
}
fn total(head: &Node) -> i32 {
    let mut sum = 0;
    for v in (Iter { next: Some(head) }) {
        sum += *v;
    }
    sum
}
