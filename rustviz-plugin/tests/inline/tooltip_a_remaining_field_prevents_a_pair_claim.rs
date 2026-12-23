fn run(o: Option<(String, String, String)>) {
    if let Some((a, b, _)) = o {
        drop((a, b));
    }
}
