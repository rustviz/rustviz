pub fn computed(v: &Vec<i32>, i: usize, next: fn() -> usize) {
            let a = &v[i + 1]; let b = &v[next()];
            let _ = (a,b);
        }
