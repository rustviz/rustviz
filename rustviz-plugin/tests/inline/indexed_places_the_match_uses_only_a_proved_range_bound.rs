pub fn prefix(v: Vec<i32>, i: usize) -> bool {
        match &v[i..] { [] => true, _ => false }
    }
