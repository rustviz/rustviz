fn next() -> Option<String> { None }

fn save(out: &mut Vec<(String, String)>, s: String) -> Option<()> {
    out.push((s, next()?));
    Some(())
}
