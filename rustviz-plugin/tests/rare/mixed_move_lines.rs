fn different(flag: bool, t: (String, (String, String), String)) {
    drop(t.0);
    if flag {
        drop(t.1);
    } else {
        drop(t.1.1);
    }
    drop(t.2);
}

fn variants(t: (Result<String, String>, String)) {
    match t.0 {
        Ok(_) => drop(t.0),
        Err(s) => drop(s),
    }
    drop(t.1);
}

fn sibling(t: (Result<String, String>, String, String)) {
    drop(t.1);
    match t.0 {
        Ok(_) => drop(t.0),
        Err(s) => drop(s),
    }
    drop(t.2);
}

fn main() {}
