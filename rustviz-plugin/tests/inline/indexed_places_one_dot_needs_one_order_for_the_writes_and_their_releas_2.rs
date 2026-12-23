fn switch(slots: &mut Vec<&mut i32>, cond: bool) {
            if cond { *slots[1] += 10; } else { *slots[0] += 11; }
        }
