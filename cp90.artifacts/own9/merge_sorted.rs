fn merge(left: Vec<i32>, right: Vec<i32>) -> Vec<i32> {
    let mut merged = Vec::with_capacity(left.len() + right.len());
    let mut l = left.into_iter().peekable();
    let mut r = right.into_iter().peekable();
    loop {
        match (l.peek(), r.peek()) {
            (Some(a), Some(b)) => {
                if a <= b {
                    merged.push(l.next().unwrap());
                } else {
                    merged.push(r.next().unwrap());
                }
            }
            (Some(_), None) => merged.extend(l.by_ref()),
            (None, Some(_)) => merged.extend(r.by_ref()),
            (None, None) => break,
        }
    }
    merged
}

fn main() {
    let odd = vec![1, 3, 5];
    let even = vec![2, 4];
    let all = merge(odd, even.clone());
    println!("{all:?} {even:?}");
}
