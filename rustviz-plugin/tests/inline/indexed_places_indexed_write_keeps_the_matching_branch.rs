pub fn arms(slots: &mut Vec<&mut i32>, flag: bool) {
        if flag {
            *slots[0] += 1;
        } else {
            *slots[1] += 1;
        }
    }
