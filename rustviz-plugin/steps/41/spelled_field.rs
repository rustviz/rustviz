#![allow(unused)]

struct Flag {
    other: bool,
    r#type: bool,
}

impl<'a> Flag {
    fn kind(self: &'a Self) -> &'a bool {
        return &((self) /* .other */
            .r#type);
    }
}

fn read(f: Flag) {
    let k = Flag::kind(&f);
    let again = k;
    let moved = f;
}
