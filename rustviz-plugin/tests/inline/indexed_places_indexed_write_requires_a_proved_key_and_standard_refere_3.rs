pub fn computed(slots: &mut Vec<&mut i32>, i: usize) {
            *slots[i + 1] += 1;
        }
