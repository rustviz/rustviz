#![allow(unused, non_camel_case_types)]

mod r#mod {
    pub struct r#type(pub u8);
    pub enum r#enum {
        r#match { r#in: r#type, r#where: String }
    }
}

fn spelling(r#in: r#mod::r#type, word: String) -> r#mod::r#enum {
    let label = r#mod::r#enum::r#match {
        r#in,
        r#where: word,
    };
    label
}

enum r#Shade {
    r#Blue { r#value: u8 },
}

fn also_raw(n: u8) -> r#Shade {
    r#Shade::r#Blue { r#value: n }
}
