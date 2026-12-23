fn run(abort: bool, s: String) -> String {
    if abort {
        let consume = move || drop(s);
        consume();
        return String::from("aborted");
    }
    s
}
