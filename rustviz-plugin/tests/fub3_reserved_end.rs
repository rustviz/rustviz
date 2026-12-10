// fubatch3 item 3: `out.push(a.parse::<i32>()?)` reserves out for push's
// mutable borrow (a two-phase borrow) before the `?`; on the `?`'s early
// return push is never called, so that borrow never starts. Base said the
// mutable borrow ends there and "this was the borrow push took".
fn both(a: &str, b: &str) -> Result<Vec<i32>, std::num::ParseIntError> {
    let mut out = Vec::new();
    out.push(a.parse::<i32>()?);
    out.push(b.parse::<i32>()?);
    Ok(out)
}

fn all(items: &[&str]) -> Result<Vec<i32>, std::num::ParseIntError> {
    let mut nums = Vec::new();
    for s in items {
        nums.push(s.parse::<i32>()?);
    }
    Ok(nums)
}

fn first(o: Option<i32>) -> Vec<i32> {
    let mut v = Vec::new();
    v.push(match o {
        Some(x) => x,
        None => return Vec::new(),
    });
    v
}

fn main() {
    let _ = both("1", "2");
    let _ = all(&["3"]);
    let _ = first(Some(4));
}
