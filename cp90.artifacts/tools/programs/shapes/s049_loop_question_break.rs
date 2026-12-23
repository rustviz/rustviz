use std::io::{self, BufRead};

fn read_lines(input: &mut impl BufRead) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        let size = input.read_line(&mut line)?;
        if size == 0 {
            break;
        }
        lines.push(line);
    }
    Ok(lines)
}
