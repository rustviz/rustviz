struct IntoIter(Vec<String>);
impl Iterator for IntoIter {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        self.0.pop()
    }
}
fn run(values: IntoIter) {
    for part in values {
        drop(part);
    }
}
