fn changed(g: &Vec<Vec<i32>>, mut i: usize, j: usize) -> &i32 {
        i += 1;
        &g[j][i]
    }
