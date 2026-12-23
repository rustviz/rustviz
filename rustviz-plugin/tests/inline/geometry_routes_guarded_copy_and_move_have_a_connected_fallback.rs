fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        (x, s) => (x, s),
    }
}
