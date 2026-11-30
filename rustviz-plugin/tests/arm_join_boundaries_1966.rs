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

fn guarded_match(input: Option<String>, flag: bool) -> String {
    let mut trace = String::new();
    let saved;
    match input {
        Some(binding) if flag => {
            let _guard = Guard(&mut trace);
            saved = binding;
        }
        _ => {
            saved = String::from("fallback");
        }
    }
    saved
}

fn let_else_store(input: Option<String>) -> String {
    let Some(saved) = input else {
        return String::from("fallback");
    };
    saved
}

fn nested_join(flag: bool, other: bool, input: String) -> String {
    let saved;
    let mut trace = String::new();
    if flag {
        if other {
            let _guard = Guard(&mut trace);
            saved = input;
        } else {
            saved = String::from("inner fallback");
        }
    } else {
        saved = String::from("outer fallback");
    }
    saved
}

fn loop_in_arm(flag: bool, input: String) -> String {
    let saved;
    let mut trace = String::new();
    if flag {
        saved = loop {
            let _guard = Guard(&mut trace);
            break input;
        };
    } else {
        saved = String::from("fallback");
    }
    saved
}
