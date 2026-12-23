struct Other;
    impl Other {fn index(&self, i: usize) -> i32 { i as i32 }}
    fn plain(a: &Vec<i32>, b: &Other, i: usize, j: usize) -> i32 {
        a[i] + b.index(j)
    }
