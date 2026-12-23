pub fn binding(v: Vec<String>) -> bool {
        let r = &v[..];
        match r { [] => true, _ => false }
    }
