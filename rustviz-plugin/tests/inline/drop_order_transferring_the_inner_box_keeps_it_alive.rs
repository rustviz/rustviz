fn unwrap_once(b: Box<Box<String>>) -> Box<String> {
    *b
}
