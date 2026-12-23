struct Counter;
impl Counter {
    fn next(&mut self) -> Option<u8> { None }
}
fn f(mut it: Counter, mut it2: Counter) {
    while let Some(x) = it.next() { drop(x); }
    while let Some(y) = it2.next() { drop(y); }
    drop(it2);
}
