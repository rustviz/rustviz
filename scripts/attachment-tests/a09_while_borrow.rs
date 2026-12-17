fn main() {
    let mut v = vec![1, 2, 3];
    let mut total = 0;
    while let Some(x) = v.last() {
        total += *x;
        if total > 4 {
            break;
        }
        v.pop();
    }
    v.push(total);
}
