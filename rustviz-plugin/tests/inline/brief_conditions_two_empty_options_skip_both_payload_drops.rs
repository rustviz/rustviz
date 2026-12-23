pub fn g(p: (Option<String>, Option<String>)) -> String {
    let ((Some(s), None) | (None, Some(s))) = p else {
        return String::new();
    };
    s
}
