struct S { r#type: String }

fn direct(the: S) -> String {
    the.r#type
}

fn captured(the: S) {
    let use_it = || the.r#type.len();
    use_it();
}

fn main() {}

// The name is a raw identifier in the expression and in the capture.
// Expect "the.r#type", including the r# when a closure uses the field.
