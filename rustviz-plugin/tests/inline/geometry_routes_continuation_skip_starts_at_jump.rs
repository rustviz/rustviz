struct Step(usize);
impl Drop for Step {
    fn drop(&mut self) {}
}

fn sum_valid(items: Vec<Option<String>>) -> usize {
    let mut total = 0;
    for (i, item) in items.into_iter().enumerate() {
        let _step = Step(i);
        let Some(s) = item else {
            continue;
        };
        total += s.len();
    }
    total
}

fn main() {
    let _ = sum_valid(vec![None, Some(String::from("ok"))]);
}
