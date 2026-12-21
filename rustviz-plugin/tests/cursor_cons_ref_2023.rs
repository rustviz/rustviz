// #2023 sibling: a recursive enum walked by shared reference with
// `while let List::Cons(_, next) = cur` (rendered before the fix too).
enum List { Cons(i32, Box<List>), Nil }
fn len(list: &List) -> usize {
    let mut n = 0;
    let mut cur = list;
    while let List::Cons(_, next) = cur {
        n += 1;
        cur = next;
    }
    n
}
