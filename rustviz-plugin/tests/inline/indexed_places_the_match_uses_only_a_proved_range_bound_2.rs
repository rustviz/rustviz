pub fn shifting(v: Vec<i32>, mut i: usize) -> bool {
        i += 1;
        match &v[i..] { [] => true, _ => false }
    }
