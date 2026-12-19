"""Apply the j943 review's patches to a clean copy, never production.
A wrong or absent tooltip, a failed pin or a crash is not a proof kill.
Require the *unmutated* render of the same input to have a clean audit.
"""
from pathlib import Path
import json,os,sys,subprocess as sp,shutil,zlib
a=Path(__file__).parent.absolute()
b=Path(os.environ['B'])
root=b/'audit-src'
target=b/'predicate-target'
install=b/'audit-install'
if not os.getenv('AUDIT_REUSE'):
    for d in ('rustviz-plugin','rustviz-lib','rustviz-cli','rustviz','mdbook-rustviz','playground','xtask'):
        shutil.copytree(d,root/d,dirs_exist_ok=True,ignore=shutil.ignore_patterns('node_modules','target','.git'))
    for f in ['Cargo.toml','rust-toolchain.toml','Cargo.lock']:
        shutil.copy2(f,root/f)
    base=root/'rustviz-plugin/src/text_oracle/v2'
    for patch in sorted((a/'review25').glob('patch_mutants*.py')):
        sp.run([sys.executable,patch,base],check=True)
    for file,methods in [('state',['final_value']),('visits',['normal','anchored','single_entry']),
                         ('caller',['direct_use','precedes']),('delivery',['activation_in_product'])]:
        path=base/'verify'/(file+'.rs')
        source=path.read_text()
        for method in methods:
            assert '    fn '+method+'(' in source
            source=source.replace('    fn '+method+'(','    pub(super) fn '+method+'(')
        path.write_text(source)
    path=base/'verify/binding.rs'
    path.write_text(path.read_text().replace('    operands: BTreeMap<Location','    pub(super) operands: BTreeMap<Location'))
    verify=base/'verify.rs'
    source=verify.read_text().replace('    let mut state = state::State::new(tcx, bwf, &md);',
      '    let mut state = state::State::new(tcx, bwf, &md);\n    challenge_predicates(&c,requests);')
    verify.write_text(source+(a/'review25/witness.rs').read_text())
    exec((a/'review25/challenges.py').read_text())
    with (b/'audit-build.log').open('w') as log:
        sp.run(['cargo','build','--locked','-p','rustviz-plugin'],cwd=root,check=True,
           env=dict(os.environ,CARGO_PROFILE_DEV_DEBUG='0',CARGO_TARGET_DIR=str(target)),stdout=log,stderr=log)
    (install/'bin').mkdir(parents=True,exist_ok=True)
    for f in ('rv-plugin-driver','cargo-rv-plugin'):
        shutil.copy2(target/'debug'/f,install/'bin'/f)
def test(m,example,challenge='',raw=False):
    version='audit-case-'+(m or 'control')
    env=dict(os.environ,RVM=m,SAVELOG='1',RV3_PREDICATE=challenge,PINNED=str(install),RV3_CONTRACT='1',JOBS='3')
    if (a/'review25/examples'/(example+'.rs')).exists():
        env['GENERATED']=str(a/'review25/examples')
    run=sp.run([sys.executable,a/'render.py',version,example+'.rs'],env=env,capture_output=True,text=True,check=True)
    line,=run.stdout.splitlines()
    name,ok,_=line.split()
    assert ok=='ok',line
    data=json.loads(zlib.decompress((b/version/(name+'.z')).read_bytes()))
    if raw:return data['audit']
    if challenge:
        signals=[line for line in (b/version/(name+'.stderr')).read_text().splitlines() if line.startswith('UNIT '+challenge+' ')]
        assert signals,(m,challenge,example,'dormant')
        return signals
    return [json.loads(e)['reason'] if e.startswith('{') else e for e in data['audit']['errors']]
cases={
 'M01':'c10_08_generic_by_value','M03':'aggregate_reborrow_1657','M04':'c10_01_largest_generic',
 'M05':'c10_01_largest_generic','M09':'break_outer_labeled_loop_drops_two_nested_scopes',
 'M06':'c10_01_largest_generic','M07':'c10_01_largest_generic','M12':'int_order',
 'M36':'progen_1968_6607_repointed_copy_hold_end',
 'M13':'c4_07_first_word_loop','M15':'c10_08_generic_by_value','M20':'variants','M21':'btree_prune_one_child_drop_flag',
 'M23':'dead_else_review_1873','M28':'c15_01_box_deref',
 'M36,M10':'progen_1968_6607_repointed_copy_hold_end'}
failed=[]
for m,fixture in cases.items():
    if sys.argv[1:] and m not in sys.argv[1:]:continue
    assert not test('',fixture),fixture
    bad=test(m,fixture)
    valid=sorted(set(e for e in bad if e.startswith('recheck: ')))
    if not valid:failed.append(m)
    print(m,fixture,'killed' if valid else 'SURVIVED',valid,flush=True)
print('proof audit survivors',failed,flush=True)
for i in (8,17,18,19,26,27,29,30,31,32,33,34):
    m=f'M{i:02}'
    if sys.argv[1:] and m not in sys.argv[1:]:continue
    fixture='switch_ref' if i in (17,18) else 'paths'
    control=test('',fixture,m)
    invalid=test(m,fixture,m)
    valid=all(' passed ' in s for s in control) and any(' failed ' in s for s in invalid)
    if not valid:failed.append(m)
    print(m,'unit',control[0] if valid else control,'killed' if valid else 'SURVIVED',invalid[:1],flush=True)
# In the backstop tests the same challenge (producer error)
# is active in both runs. Disable only the guard under test.
for m,fixture,producer in [
        ('M02','move_to_self',''),('M10',cases['M36'],'M36'),
        ('M11',cases['M04'],''),('M16','paths',''),
        ('M24','variants',''),('M25',cases['M04'],'')]:
    if sys.argv[1:] and m not in sys.argv[1:]:continue
    control=test(producer,fixture,m)
    invalid=test(','.join(filter(None,[producer,m])),fixture,m)
    valid=any(' passed ' in r for r in control) and all(' failed ' in r for r in invalid)
    if not valid:failed.append(m)
    print(m,'backstop',next((s for s in control if ' passed ' in s),control[:2]),'killed' if valid else 'SURVIVED',invalid[:2],flush=True)
if not sys.argv[1:] or 'M14' in sys.argv:
    control=test('M13',cases['M13'])
    errors=test('M13,M14',cases['M13'])
    valid='recheck: missing path condition' in control and 'recheck: missing path condition' not in errors
    if not valid:failed.append('M14')
    print('M14 backstop', 'killed' if valid else 'SURVIVED',flush=True)
for m,fixture,kind in [('M22','macro_take','Consumed'),('M35','arg_pattern','Parameter')]:
    if sys.argv[1:] and m not in sys.argv[1:]:continue
    # The record loss alone could be a fixture pin. Also require a
    # compiler-based failure in the actual guard or producer.
    baseline=test('',fixture,m)
    altered=test(m,fixture,m)
    paired=([line.replace(' passed ',' failed ') for line in baseline]==altered
            and all(' passed ' in line for line in baseline))
    print(m,'compiler premise',len(baseline),paired,baseline[:2],altered[:2],flush=True)
    def select(id):
        data=test(id,fixture,raw=True)
        return [f for r in data['records'] if (f:=r['fact'])['kind']==kind and
            (f.get('macro_name')=='take' if m=='M22' else f['dest']['name'].lower()=='parameter 1')]
    control=select('')
    invalid=select(m)
    valid=paired and len(control)==(1 if m=='M22' else 2) and not invalid
    if not valid:failed.append(m)
    print(m,'record',kind,len(control),len(invalid),'killed' if valid else 'SURVIVED',flush=True)
print('all survivors',failed)
sys.exit(int(bool(failed)))
