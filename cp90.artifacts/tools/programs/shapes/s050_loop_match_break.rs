fn drain(mut stack: Vec<String>) -> usize {
    let mut letters = 0;
    loop {
        match stack.pop() {
            Some(word) => letters += word.len(),
            None => break,
        }
    }
    letters
}
