fn pick<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),

        // no binding before this row
        (n, left) => (n, left),
    }
}
