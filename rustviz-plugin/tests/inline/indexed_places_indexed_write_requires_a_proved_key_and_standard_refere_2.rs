pub fn changed(slots: &mut Vec<&mut i32>, mut i: usize) {
            *slots[i] += 1;
            i += 1;
            *slots[i] += 1;
        }
