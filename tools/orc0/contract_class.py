#!/usr/bin/env python3
"""contract_class.py CONTRACT-MISSING.jsonl > OUT.tsv: orc0's cause for each missing / forbidden contract item of
`corpus_teaching_contract_coverage` (records with a non-empty `missing` or `forbidden`, filtered from
contract-coverage.jsonl). The rules are orc0's reading of 2-4 examples per (rule, fact, argument shape); see the
report's table. Columns: cause, verdict, rule, fact, fixture, line, var, args, text."""
import json, re, sys
CALLEE = re.compile(r'^[a-z_][a-z0-9_]*!?$')
def cause(rule, fact, args, text, info, mf):
    a = ' '.join(args) if isinstance(args, list) else str(args)
    if mf == 'F':
        if rule == 'PART.F1' and 'Box' in text: return 'F-box-contents-called-resource-moved', 'student-visible wording (contradicts next clause)'
        if rule == 'G6.F1': return 'F-g6-borrowed-state', 'check'
        return f'F-{rule}-true-text', 'contract too strict'
    if any(x in a for x in ('f)', '(outer', 'adder(', '(||')): return 'K-arg-parse', 'contract artefact'
    if rule == 'CENSUS.DROP': return 'D-drop-in-hidden-or-async-fn', 'contract artefact (no body model)'
    if rule == 'CENSUS.RESULT': return 'D-result-not-drawn-protocol-or-macro', 'design gap'
    if rule == 'CENSUS.TRANSFER':
        cls = args[2] if len(args) > 2 else ''
        if 'dest_unnamed' in cls: return 'T-destination-not-modelled', 'design gap (temporaries / compiler places)'
        if 'folded:try' in cls: return 'T-try-value-copy-folded', 'design gap (`?` values)'
        if 'not_drawn' in cls: return 'T-no-endpoint', 'design gap (#2025 coercions, `?` in args)'
        internal = re.search(r"unnamed roles: .*(iterator|temporary|println|format|for loop)", ' '.join(info))
        if cls.startswith('end folded'): return ('T-end-unnamed-internal-holder' if internal else 'T-end-unnamed-role'), ('contract too strict' if internal else 'missing name (minor)')
        if cls.startswith('borrow drawn'): return 'T-borrow-drawn-holder-unnamed', 'missing name (minor)'
        return 'T-other', '?'
    if any(x in a for x in ('<temporary>', '<iterator>')): return 'N-internal-name-required', 'contract too strict'
    if rule == 'REF.R2':
        if '<caller>' in a: return 'R-ref-target-caller-unstated', 'missing (minor)'
        return 'R-region-lenders-vs-row-target', 'contract too strict (wording follows what runs)'
    if rule in ('OWN.C4', 'OWN.C2') and ('moved out' in text): return 'P-partly-moved-short-stroke', 'missing part/held loans (minor)'
    if rule == 'OWN.C4': return 'H-holder-stroke-omits-lenders', 'missing (student-visible)'
    if rule == 'OWN.C2': return 'P-partly-moved-short-stroke', 'missing part/held loans (minor)'
    if rule == 'OWN.C3': return 'M-maybe-without-why', 'missing (student-visible)'
    if rule == 'OWN.C5': return 'Z-closure-captures-unnamed', 'design gap (closures)'
    if rule == 'OWN.C1':
        return ('L-lender-stroke-names-other-holder', 'contract too strict') if 'while' in text and 'in use' in text else ('L-lender-stroke-no-holder', 'missing (minor)')
    if rule == 'REL.R2':
        if 'held this borrow' in text or "isn't used while it holds" in text or 'uses this borrow' in text or 'end of the borrow' in text: return 'E-release-names-variable-not-callee', 'contract too strict'
        return 'E-release-no-holder', 'missing (minor)'
    if rule == 'REL.H1':
        if fact == 'holder_last_use' or fact == 'released': return 'E-holder-end-caller-continuation', 'check'
        if 'this is the borrow of' in text or 'borrow of ' in text: return 'E-holder-end-names-owner-not-ref', 'contract too strict'
        return 'E-holder-end-no-lender', 'missing (minor)'
    if rule in ('LEND.R2',) or (rule == 'REL.C2' and 'signature ties two' in text): return 'S-two-input-signature-other-unnamed', 'missing name (minor)'
    if rule == 'REL.C2': return 'E-passed-on-continuing-holder-unnamed', 'missing (minor)'
    if rule == 'JOIN.R1': return 'J-join-usability-unstated', 'missing (minor)'
    if rule == 'PART.R2': return 'P-field-dot-parent-partly-moved-unstated', 'missing (minor)'
    if rule == 'MOVE.R3': return 'X-move-destination-unnamed', 'missing (student-visible)'
    if rule == 'MOVEIN.R2': return 'X-move-in-source-is-call-not-receiver', 'contract too strict'
    if rule == 'INIT.R2': return 'X-init-source-unnamed', 'missing (minor)'
    if rule == 'HOLD.R2': return 'N-internal-name-required', 'contract too strict'
    if rule == 'REASSIGN.R1': return 'A-reassign-dot-text-on-other-effect', 'check'
    if rule in ('G3', 'LANE.R1'): return 'G-path-label-missing', 'missing (minor)'
    if rule in ('DROP.R2', 'DROP.R1'):
        return ('D-unreachable-brace', 'contract artefact') if 'No path reaches' in text else ('D-drop-unstated-on-dot', 'check')
    return f'O-{rule}', 'single'
for l in open(sys.argv[1]):
    j = json.loads(l)
    for mf, items in (('M', j['missing']), ('F', j['forbidden'])):
        for m in items:
            c, v = cause(m[0], m[2], m[3], j['text'], j['info'], mf)
            print('\t'.join([c, v, m[0], m[2], j['fixture'], str(j['line']), j['var'], json.dumps(m[3]), j['text'][:300]]))
