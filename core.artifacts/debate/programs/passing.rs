fn fill(v: &mut Vec<i32>) { v.push(0); }
fn keep<T>(t: T) -> T { t }
pub fn call(v: &mut Vec<i32>) { fill(v); v.push(1); }
pub fn typed(v: &mut Vec<i32>) { let w: &mut Vec<i32> = v; w.push(1); v.push(2); }
pub fn plain(v: &mut Vec<i32>) { let w = v; w.push(1); }
pub fn generic(v: &mut Vec<i32>) { keep(v).push(1); }
