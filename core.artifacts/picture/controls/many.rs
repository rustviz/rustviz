// One dot and at least ten separate one-character pieces on a row.
fn decisions(x: bool) -> bool {
    x && x && x && x && x && x && x && x && x && x && x && x
}

fn take(s: String) {
    drop((s.len(), s.len(), s.len(), s.len(), s.len(), s.len(), s.len()));
}
