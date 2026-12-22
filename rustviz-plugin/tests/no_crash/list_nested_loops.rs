// A cursor moved on in an inner loop as well.
struct Node { value: i32, next: Option<Box<Node>> }

fn skip_runs(mut cur: &Node) -> i32 {
    let mut runs = 0;
    loop {
        runs += 1;
        while let Some(next) = &cur.next {
            if next.value != cur.value { break; }
            cur = next;
        }
        match &cur.next {
            Some(next) => cur = next,
            None => return runs,
        }
    }
}
