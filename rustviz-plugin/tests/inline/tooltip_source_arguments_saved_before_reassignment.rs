struct Source;
impl Source {
    fn add(&self, out: &mut Vec<usize>, n: usize) {
        out.push(n);
    }
}
fn main() {
    let mut left = vec![1];
    let mut right = vec![2];
    let mut p = &mut left;
    Source.add(p, { p = &mut right; p.len() });
    println!("{left:?} {right:?}");
}
