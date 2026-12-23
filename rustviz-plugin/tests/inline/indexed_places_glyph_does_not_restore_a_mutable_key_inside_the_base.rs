fn later(g: &Vec<Vec<i32>>, i: usize, mut j: usize) -> &i32 {
        j += 1;
        &g[j][i]
    }
