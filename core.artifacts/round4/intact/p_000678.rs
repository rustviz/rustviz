struct Hold<'a> { r: &'a String }
pub fn run(mut s: String, flag: bool) -> Result<String, i32> {
    let mut t = String::from("a");
    let mut p: Option<String> = if flag { Some(String::from("a")) } else { None };
    let mut u = vec![4, 5];
    let hd1 = Hold { r: &s };
    let hr2 = &hd1;
    let _ = hr2.r.len();
    let mut cl3 = || {
        if flag {
            if let Some(ref x) = p && !x.is_empty() && flag {
                let _ = x.len();
                match p {
                    Some(x) => {
                        let _ = x.len();
                        let m3 = &mut s;
                    }
                    None => {
                        let dm3 = &mut s;
                        *dm3 = String::from("dw");
                    }
                }
                p = if flag { Some(String::from("ok")) } else { None };
            }
            let hd3 = Hold { r: &t };
            let hr4 = &hd3;
            let _ = hr4.r.len();
        }
    };
    cl3();
    Ok(t)
}
