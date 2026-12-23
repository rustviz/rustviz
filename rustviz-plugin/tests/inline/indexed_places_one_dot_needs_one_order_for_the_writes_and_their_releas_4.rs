fn replaced(slots: &mut Vec<Box<i32>>) {
            *slots[1] = 4; slots[0] = Box::new(0); *slots[0] = 1;
        }
