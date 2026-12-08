// shape: cxrt1: references in alternative Result payloads.
// Found by cxrt1 (p19_result_as_deref); only the active variant has a stored reference.
pub fn demo(input: Result<String, String>) -> String {
    let viewed = input.as_deref();
    let width = match viewed {
        Ok(text) => text.len(),
        Err(error) => error.len(),
    };
    let mut owned = input.unwrap_or_else(|error| error);
    let suffix = width.to_string();
    owned.push_str(&suffix);
    owned
}
