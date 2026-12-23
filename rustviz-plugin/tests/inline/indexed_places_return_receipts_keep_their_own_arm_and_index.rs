pub fn branches(v: &Vec<i32>, pick: bool) -> &i32 {
        if pick { &v[1] } else { &v[0] }
    }
