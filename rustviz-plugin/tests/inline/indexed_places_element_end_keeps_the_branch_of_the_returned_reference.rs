pub fn selected(v: &mut Vec<i32>, side: bool) {
        if side {
            let a = &mut v[1]; *a = 4;
        } else {
            let b = &mut v[0]; *b = 5;
        }
    }
