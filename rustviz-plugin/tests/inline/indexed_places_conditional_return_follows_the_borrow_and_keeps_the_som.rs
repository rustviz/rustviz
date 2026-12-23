fn get_or_push<'a>(v: &'a mut Vec<String>, key: &str) -> &'a mut String {
            if let Some(pos) = v.iter().position(|s| s == key) {
                return &mut v[pos];
            }
            v.push(String::from(key));
            v.last_mut().unwrap()
        }
