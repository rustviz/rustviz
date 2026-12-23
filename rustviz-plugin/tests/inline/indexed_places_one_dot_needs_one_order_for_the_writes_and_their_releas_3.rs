fn side(slots: &mut Vec<&mut i32>, cond: bool) {
            *slots[1] = 0; if cond { *slots[0] += 1; } *slots[1] += 1;
        }
