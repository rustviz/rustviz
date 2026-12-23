fn run() -> usize {
    let mut backing = String::from("hello world");
    let slice_from = |n: usize| &backing[n..];
    let tail = slice_from(6);
    let len = tail.len();
    backing.push('!');
    len + backing.len()
}
