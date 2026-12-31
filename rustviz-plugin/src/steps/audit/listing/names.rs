//! Read the entire table of local type names against rustc. Rebuild
//! each path from its components, restoring raw identifiers. Test the
//! spelling one can actually use as a label, including visible dates.
use super::*;
use crate::steps::lowered::types::spelling;
use crate::steps::whole::Title;
use rustc_hir::def_id::DefId;

fn path(tcx: TyCtxt<'_>, mut id: DefId) -> (String, String) {
    let primitive = rustc_hir::PrimTy::from_name(tcx.item_name(id)).is_some();
    let mut key = Vec::new();
    let mut parts = Vec::new();
    for data in tcx.def_path(id).data.iter().rev() {
        let sym = data.as_sym(true).to_string();
        key.push(sym.clone());
        let part = match data.data.get_opt_name() {
            Some(n) if spelling(tcx, id, n).starts_with("r#") => format!("r#{sym}"),
            _ => sym,
        };
        parts.push(part);
        id = tcx.parent(id);
    }
    if primitive
        || (parts.len() == 1 && ["String", "Option", "Box", "Vec"].contains(&parts[0].as_str()))
    {
        parts.push("crate".into());
    }
    parts.reverse();
    (key.join("::"), parts.join("::"))
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let mut keys = BTreeMap::<String, usize>::new();
    let mut lines = BTreeMap::<(String, usize), usize>::new();
    let mut bytes = BTreeMap::<(String, usize), usize>::new();
    let mut types = vec![];
    for def in tcx.iter_local_def_id() {
        if !matches!(tcx.def_kind(def), DefKind::Struct | DefKind::Enum) {
            continue;
        }
        let id = def.to_def_id();
        let (key, name) = path(tcx, id);
        let site = tcx
            .def_ident_span(id)
            .filter(|s| s.ctxt().is_root())
            .and_then(&locate)
            .filter(|s| !file.author.hidden.contains(&s.first));
        *keys.entry(key.clone()).or_default() += 1;
        if let Some(s) = site {
            *lines.entry((key.clone(), s.first)).or_default() += 1;
            *bytes.entry((key.clone(), s.start)).or_default() += 1;
        }
        types.push((id, key, name, site));
    }
    ensure!(
        types.len() == file.names.len(),
        "incomplete list of local types"
    );
    let mut distinct = BTreeSet::new();
    for (id, key, name, site) in types {
        let size = name.len();
        let expected = if keys[&key] == 1 {
            Some(name)
        } else if let Some(site) = site.filter(|s| bytes[&(key.clone(), s.start)] == 1) {
            let rows = file.text[..site.start]
                .split('\n')
                .enumerate()
                .filter(|(i, _)| !file.author.hidden.contains(&(i + 1)));
            let mut number = 0;
            let mut col = 0;
            for (_, prefix) in rows {
                number += 1;
                col = prefix.chars().map(char::len_utf16).sum::<usize>() + 1;
            }
            if lines[&(key, site.first)] == 1 {
                Some(format!("{name} (L{number})"))
            } else {
                Some(format!("{name} (L{number}, C{col})"))
            }
        } else {
            None
        };
        if let Some(title) = &expected {
            ensure!(distinct.insert(title.clone()), "ambiguous type name");
        }
        let checked = expected.map(|text| Title { text, bytes: size });
        ensure!(
            file.names.get(&id.index.as_u32()) == Some(&checked),
            "type name differs from its definition"
        );
    }
    Ok(())
}
