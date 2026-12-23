use std::ops::Index;
    fn reverse(a: &Vec<i32>, b: &Vec<i32>, i: usize, j: usize) -> i32 {
        *b.index(j) + a[i]
    }
