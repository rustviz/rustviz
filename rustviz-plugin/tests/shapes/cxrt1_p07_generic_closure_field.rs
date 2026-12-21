// shape: cxrt1: generic closure field.
// Found by cxrt1 (p07_generic_closure_field); rustc witnesses reproduced by cxfix1.
struct Task<F> { run: F }
pub fn demo() -> String {
    let mut output = String::new();
    let mut task = Task { run: |part: &str| output.push_str(part) };
    (task.run)("a");
    (task.run)("b");
    let mut callback = task.run;
    callback("c");
    drop(callback);
    output
}
