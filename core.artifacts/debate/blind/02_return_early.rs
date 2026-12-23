fn keep(done: bool, s: String) -> usize {
    if done {
        drop(s);
        return 0;
    }
    s.len()
}
