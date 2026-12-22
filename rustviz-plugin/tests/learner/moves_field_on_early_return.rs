struct Reply {
    code: u32,
    body: String,
    error: Option<String>,
}

fn read(reply: Reply) -> Result<String, String> {
    if let Some(error) = reply.error {
        return Err(error);
    }
    if reply.code == 200 {
        Ok(reply.body)
    } else {
        Err(format!("code {} with {}", reply.code, reply.body))
    }
}

fn main() {
    let good = Reply { code: 200, body: String::from("page"), error: None };
    let bad = Reply { code: 500, body: String::from("oops"), error: None };
    println!("{:?} {:?}", read(good), read(bad));
}
