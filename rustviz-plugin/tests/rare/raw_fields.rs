struct S { r#type: String }

fn direct(the: S) -> String {
    the.r#type
}

fn captured(the: S) {
    let use_it = || the.r#type.len();
    use_it();
}

fn main() {}
