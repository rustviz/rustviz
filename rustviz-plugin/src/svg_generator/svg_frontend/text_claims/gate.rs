//! Display policy at the final carrier, after folding and computation.
//! Do not infer a path, loan, or lender from the rendered English.
use super::*;

fn bounds(v: &Value) -> Option<Range> {
    Some([v[0].as_u64()? as usize, v[1].as_u64()? as usize])
}

// A skipped check is not a counterexample. Narrow only a simple
// holder or permission assertion on an unstable stroke. In particular
// preserve separate explanations about paths and remaining holders.
fn uncertain<'a>(
    record: &'a Value,
    checker: &crate::text_oracle::Checker,
) -> Option<(&'a str, String)> {
    let claims = record["claims"].as_array()?;
    let template = claims.first()?["template"].as_str()?;
    if !matches!(template, "binding.lent" | "binding.holds")
        || !claims.iter().any(|c| c["oracle"] == "skip")
    {
        return None;
    }
    // A skipped companion with a stricter span requirement is not
    // evidence against the holder. A later move can be outside this
    // stroke. Narrow only on a skipped primary identity check.
    let uncertain = |h| {
        claims
            .iter()
            .any(|c| c["template"] == template && c["oracle"] == "skip" && checker.unstable(c, h))
    };
    let text = record["text"].as_str()?;
    let slot = record["slots"][0]["text"].as_str()?;
    let body = text.strip_suffix('.').unwrap_or(text);
    let words = if template == "binding.lent" {
        if let Some((owner, who)) = body.split_once(" is being shared by one or more variables. ") {
            let h = who.strip_suffix(" holds a shared borrow")?;
            if h.contains(". ") || !uncertain(Some(h)) {
                return None;
            }
            format!("If {owner} is shared through {h}, {slot} is read-only while that borrow lasts")
        } else {
            let (owner, who) = body.split_once(" is mutably borrowed by ")?;
            let h = who.strip_suffix(&format!("; {slot} can't be used until the borrow ends"))?;
            if h.contains(". ") || !uncertain(Some(h)) {
                return None;
            }
            format!(
                "If {owner} is mutably borrowed by {h}, {slot} can't be used until the borrow ends"
            )
        }
    } else {
        let shared_slot_prefix = format!(
            "{slot} mutably borrows a shared reference. You can replace *{slot}, but direct assignment to **{slot} is forbidden"
        );
        let (prefix, tail) = if let Some(rest) = body.strip_prefix(&format!("{shared_slot_prefix}. ")) {
            (shared_slot_prefix.as_str(), rest)
        } else {
            body.split_once(". ")?
        };
        if tail.contains(". ")
            || !tail.starts_with(&format!("{slot} is a "))
            || !tail.contains(" reference to ")
        {
            return None;
        }
        if !uncertain(None) {
            return None;
        }
        let (_, target) = tail.split_once(" reference to ")?;
        if prefix == shared_slot_prefix {
            format!("If {slot} mutably borrows a shared reference to {target} with exclusive access, you can replace *{slot}, but direct assignment to **{slot} is forbidden")
        } else if prefix.starts_with(&format!(
            "{slot} holds a mutable reference; it can read and write the borrowed "
        )) {
            let noun = prefix.split_whitespace().last()?;
            format!("If {slot} holds a mutable reference to {target} with exclusive access, it can read and write the borrowed {noun}")
        } else if prefix.starts_with(&format!(
            "{slot} holds an immutable reference; it can read the borrowed "
        )) {
            let noun = prefix.split_whitespace().last()?;
            if claims.iter().any(|c| checker.changed_by_call(c)) {
                format!("The call can change which {noun} {slot} refers to. Its shared reference need not point to {target}")
            } else {
                format!("If {slot} is a shared reference to {target}, it can read that {noun} while the reference is valid")
            }
        } else {
            return None;
        }
    };
    Some((template, punctuate(words, text)))
}

fn fallback(record: &Value) -> Option<(&str, String)> {
    let claims = record["claims"].as_array()?;
    let text = record["text"].as_str()?;
    let slot = crate::expr_visitor_utils::display_text(
        record["slots"][0]["text"].as_str().unwrap_or_default(),
    );
    let rejected = claims.iter().find(|c| c["oracle"] == "fail").or_else(|| {
        claims.iter().find(|c| {
            c["oracle"] != "pass"
                && matches!(
                    c["template"].as_str(),
                    Some("last_use.one" | "flow.called" | "borrow.caller")
                )
        })
    })?;
    let template = rejected["template"].as_str()?;
    let label = match template {
        "borrow.caller" => String::new(),
        "owns" => format!("This line tracks {slot}"),
        "scope_end" => format!("Scope marker for {slot}"),
        "init.staged" => "The diagram tracks initialization here".into(),
        "last_use.one" if record["packed_borrow"] == true => format!(
            "Rust borrows {slot} here. This isn't the last use of that borrow. Rust still uses the new reference to build a tuple"
        ),
        "last_use.one" | "last_use.path" | "last_use.some" => {
            format!("This mark shows a use of {slot}")
        }
        "flow.called" => format!("Call site for {slot}"),
        "flow.write" => "This mark tracks a write".into(),
        t if t.starts_with("borrow.") => "This mark tracks borrowing".into(),
        t if t.starts_with("flow.") || t.starts_with("moved") => {
            "This mark tracks the flow of a value".into()
        }
        _ => "See the highlighted code".into(),
    };
    Some((template, punctuate(label, text)))
}

fn punctuate(mut label: String, text: &str) -> String {
    if !label.is_empty() && text.ends_with('.') {
        label.push('.');
    }
    label
}

// Edit text nodes only. Keep the span and br tags. Coordinates in the
// sidecar are visible UTF-8 byte offsets, not XML or HTML offsets.
fn splice(xml: &str, [a, b]: Range, replacement: &str) -> String {
    let html = decode(xml);
    let mut rest = html.as_str();
    let mut pos = 0;
    let mut out = String::new();
    while !rest.is_empty() {
        if let Some((tag, tail)) = rest.strip_prefix('<').and_then(|s| s.split_once('>')) {
            if tag.starts_with("span ") || matches!(tag, "span" | "/span" | "br" | "br/" | "br /") {
                let skip = if tag == "/span" {
                    pos > a && pos <= b
                } else {
                    tag.starts_with("span") && (a..b).contains(&pos)
                };
                if !skip {
                    out.push_str(&rest[..rest.len() - tail.len()]);
                }
                rest = tail;
                continue;
            }
        }
        let size = rest
            .strip_prefix('&')
            .and_then(|s| s.find(';'))
            .filter(|&i| i <= 16)
            .map(|i| i + 2)
            .filter(|&i| decode(&rest[..i]).len() < i)
            .unwrap_or_else(|| rest.chars().next().unwrap().len_utf8());
        let (token, tail) = rest.split_at(size);
        if pos == a {
            out.push_str(&rv_attrs::escape(replacement));
        }
        if pos < a || pos >= b {
            out.push_str(token);
        }
        pos += decode(token).len();
        rest = tail;
    }
    // The outer attribute is double quoted. Keep apostrophes literal,
    // including lifetimes in neighbouring, unmodified clauses.
    rv_attrs::escape(&out).replace("&apos;", "'")
}

// S5 segments point at visible text, so a replacement must also
// retire its old spelling there. Keep the original tags for a use
// or a call. A general explanation is not proof of a particular loan.
pub(super) fn statements(value: &str, changes: &[(String, String, bool)]) -> String {
    let mut out = Vec::new();
    for token in value.split_whitespace() {
        let Some((header, body)) = token.rsplit_once(';') else {
            continue;
        };
        let text = body
            .replace("%7C", "|")
            .replace("%3B", ";")
            .replace("%2C", ",")
            .replace("%20", " ")
            .replace("%25", "%");
        let plain = raw(&text);
        if let Some((_, new, retire)) = changes.iter().find(|(old, _, _)| {
            // A segment can be capitalized when it becomes the
            // first sentence of a bullet. Do not fold variable names.
            let old = old.trim_end_matches('.');
            let plain = plain.trim_end_matches('.');
            old == plain
                || old
                    .strip_prefix("The ")
                    .is_some_and(|s| plain.strip_prefix("the ") == Some(s))
        }) {
            if !retire {
                out.push(format!(
                    "{header};{}",
                    super::super::statement::seg_field(new)
                ))
            }
        } else {
            out.push(token.to_owned());
        }
    }
    rv_attrs::escape(&out.join(" "))
}

pub(super) fn apply(
    xml: &str,
    records: &mut [Value],
    changes: &mut Vec<(String, String, bool)>,
    checker: &crate::text_oracle::Checker,
) -> Option<String> {
    let mut result = None;
    for i in 0..records.len() {
        let Some([a, b]) = bounds(&records[i]["range"]) else {
            continue;
        };
        let Some((template, words)) =
            fallback(&records[i]).or_else(|| uncertain(&records[i], checker))
        else {
            continue;
        };
        let template = template.to_owned();
        let alt = borrow::narrower(&records[i], checker);
        let words = alt
            .as_ref()
            .and_then(|r| r["text"].as_str())
            .map(str::to_owned)
            .unwrap_or(words);
        let old = result.as_deref().unwrap_or(xml);
        let mut expected = raw(old);
        if expected.get(a..b) != records[i]["text"].as_str() {
            continue;
        }
        changes.push((
            expected[a..b].to_string(),
            words.clone(),
            template == "borrow.caller",
        ));
        expected.replace_range(a..b, &words);
        let new = splice(old, [a, b], &words);
        assert_eq!(raw(&new), expected);
        result = Some(new);
        let delta = words.len() as isize - (b - a) as isize;
        let adjust = |v: &mut Value| {
            if let Some([start, end]) = bounds(v) {
                if start >= b {
                    *v = json!([
                        start.checked_add_signed(delta),
                        end.checked_add_signed(delta)
                    ]);
                } else if end > a {
                    *v = Value::Null;
                }
            }
        };
        for r in records.iter_mut() {
            if bounds(&r["range"]) == Some([a, b]) {
                if !template.starts_with("binding.") {
                    r["fallback"] = json!(template);
                }
                if let Some(alt) = &alt {
                    r["claims"] = alt["claims"].clone();
                    r["slots"] = alt["slots"].clone();
                } else {
                    r["claims"] = json!([]);
                    r["slots"] = json!([]);
                }
                r["range"] = json!([a, a + words.len()]);
                r["text"] = json!(words);
                for s in r["slots"].as_array_mut().unwrap() {
                    s["range"] = json!(
                        locate(&words, s["text"].as_str().unwrap()).map(|[x, y]| [x + a, y + a])
                    );
                }
                continue;
            } else if let Some([x, y]) = bounds(&r["range"]) {
                if x <= a && b <= y {
                    let end = y.checked_add_signed(delta).unwrap();
                    r["range"] = json!([x, end]);
                    r["text"] = json!(&expected[x..end]);
                } else {
                    adjust(&mut r["range"]);
                }
            }
            adjust(&mut r["qualifier_range"]);
            if let Some(slots) = r["slots"].as_array_mut() {
                for slot in slots {
                    adjust(&mut slot["range"]);
                }
            }
        }
    }
    result
}
