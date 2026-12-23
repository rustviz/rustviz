fn take(b: Box<[String; 2]>) -> (String, String) {
    let [first, last] = *b;
    (first, last)
}
