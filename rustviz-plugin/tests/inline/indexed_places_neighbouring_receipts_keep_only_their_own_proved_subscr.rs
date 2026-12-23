pub fn same_row(v: &Vec<i32>, mut i: usize) {
        let a = &v[i]; let b = &v[0];
        i = 2;
        let c = &v[1]; let d = &v[i];
        let _ = (a, b, c, d);
    }
