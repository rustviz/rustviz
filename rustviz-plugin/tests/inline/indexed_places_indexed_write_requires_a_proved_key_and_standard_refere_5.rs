pub fn raw(slots: &mut Vec<*mut i32>) {
            unsafe { *slots[0] += 1; }
        }
