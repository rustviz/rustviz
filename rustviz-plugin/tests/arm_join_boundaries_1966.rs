struct Guard<'a>(&'a mut String);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.push('b');
    }
}

fn owner_after_arm_cleanup(flag: bool) -> String {
    let mut value = String::new();
    if flag {
        value.push('a');
    } else {
        let _guard = Guard(&mut value);
    }
    value.push('c');
    value
}

fn owner_moved_before_join(flag: bool) {
    let value = String::new();
    if flag { drop(value); } else { value.len(); }
}

fn owner_with_passive_arm(flag: bool) -> String {
    let mut value = String::new();
    if flag {
        value.push('a');
    } else {
        std::hint::black_box(flag);
    }
    value.push('c');
    value
}
