// Every pattern below can be followed by cleanup stamped with its last byte.
fn borrowed(mut words: Vec<String>) -> Option<String> {
    loop {
        let candidate = words.pop();
        match candidate {
            Some(word) if word.len() > 4 => break Some(word),
            Some(_) => continue,
            None => break None,
        }
    }
}

fn forward(mut words: Vec<String>, min: usize) -> Option<String> {
    loop {
        match words.pop() {
            Some(word) if !word.is_empty() && word.len() >= min => return Some(word),
            Some(_) => continue,
            None => return None,
        }
    }
}

fn outer(mut words: Vec<String>) -> Option<String> {
    'read: loop {
        match words.pop() {
            Some(word) if word.len() > 4 => break 'read Some(word),
            Some(_) => continue 'read,
            None => break 'read None,
        }
    }
}

fn alternative(mut values:Vec<Result<String,String>>) -> Option<String> {
    loop {
        match values.pop() {
            Some(Ok(x) | Err(x)) if !x.is_empty() => break Some(x),
            Some(_) => continue,
            None => break None,
        }
    }
}

fn bare(mut words: Vec<String>) {
    loop {
        match words.pop() {
            Some(v) if v.len() > 4 => return,
            Some(_) => continue,
            None => break,
        }
    }
}
fn braced(mut words: Vec<String>) {
    loop {
        match words.pop() {
            Some(v) if v.len() > 4 => { return; }
            Some(_) => { continue; }
            None => { break; }
        }
    }
}

fn single(mut words: Vec<String>) -> Option<String> {
    loop { match words.pop() { Some(w) if w.len()>4 => break Some(w), Some(_) => continue, None => break None } }
}

fn earlier(mut words: Vec<String>, stop: bool) -> Option<String> {
    loop {
        match words.pop() {
            Some(word) if { if stop { return None; } word.len() > 4 } => break Some(word),
            Some(_) => continue,
            None => return None,
        }
    }
}
fn main() {}
