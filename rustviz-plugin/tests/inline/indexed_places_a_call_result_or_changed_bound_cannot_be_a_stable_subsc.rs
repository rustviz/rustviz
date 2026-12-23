pub fn calls(v: Vec<String>, mut i: usize, choose: fn() -> usize) -> usize {
        i += 1;
        v[choose()].len() + v[i].len()
    }
