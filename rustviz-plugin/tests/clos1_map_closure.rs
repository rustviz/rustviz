// clos1: a closure passed to `map` is drawn where it is written too: its
// parameter x and its local s get columns on its rows (L8-L11). It runs
// when `collect` drives the iterator, not where it is written.
fn main() {
    let v = vec![1, 2, 3];
    let w: Vec<String> = v
        .iter()
        .map(|x| {
            let s = x.to_string();
            s
        })
        .collect();
    println!("{:?}", w);
}
