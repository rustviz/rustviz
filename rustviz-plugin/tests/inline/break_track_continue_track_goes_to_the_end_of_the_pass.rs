use std::mem;

fn collect_steps(mut buf: String) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..3 {
        buf.push('x');
        if i == 1 {
            out.push(mem::take(&mut buf));
            continue;
        }
        buf.push('y');
    }
    out.push(buf);
    out
}
