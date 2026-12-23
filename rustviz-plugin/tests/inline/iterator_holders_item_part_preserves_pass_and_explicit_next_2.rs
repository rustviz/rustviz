fn f(items: Vec<(String, bool)>, enabled: bool) {
    if enabled {
        for (s, stop) in items {
            if stop { break; }
            drop(s);
        }
    }
}
