use std::ops::Index;
    fn explicit(a: &Vec<i32>, b: &Vec<i32>, i: usize, j: usize) -> i32 {
        a[i] + *b.index(j)
    }
