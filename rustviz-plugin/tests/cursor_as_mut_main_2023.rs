// #2023 sibling: the as_mut cursor in main, writing through each node and
// using the list after the loop. Stack overflow before the fix.
struct List { val: i32, next: Option<Box<List>> }
fn main() {
    let mut head = Some(Box::new(List { val: 1, next: Some(Box::new(List { val: 2, next: None })) }));
    let mut cur = &mut head;
    while let Some(n) = cur.as_mut() {
        n.val += 10;
        cur = &mut n.next;
    }
    let total = head.map_or(0, |n| n.val);
    println!("{}", total);
}
