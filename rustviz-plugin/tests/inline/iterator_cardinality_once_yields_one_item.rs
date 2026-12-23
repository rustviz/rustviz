fn run(s: String) {
    for part in std::iter::once(s) {
        drop(part);
    }
}
