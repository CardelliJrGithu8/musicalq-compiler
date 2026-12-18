"""C070 immutable Computed machine parent and shared resource context; no DSP."""
from pathlib import Path
import hashlib,importlib,importlib.util,json,sys,zipfile

if not sys.dont_write_bytecode or not sys.flags.ignore_environment or sys.flags.optimize:
    raise RuntimeError('Pinned Python -E -B without optimization required')
P=Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
H=P/'artifacts/development-C070';PD=P/'docs/development/C070';A=P/'artifacts/checkpoint-C070-01'
TEMP=P/'artifacts/temp-C070-01';BUILD=P/'artifacts/build-C070-01'
SOURCE=P/'artifacts/source-C070-01';NATIVE=P/'artifacts/checkpoint-C070-native-01'
OLDH=P/'artifacts/development-C069';OLDPD=P/'docs/development/C069';OLDA=P/'artifacts/checkpoint-C069-01'
OBJECT=OLDA/'positive/original.obj';LISTING=OLDA/'positive/objdump.stdout';MACHINE=OLDA/'positive/audit.json'
OBJECT_SHA='ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
LISTING_SHA='2f6b84d86bf84e9b787e248aff3f615f442ff0959c18b947ef8e746d8dfe8725'
MACHINE_SHA='4c25b020a8849376727a3bf02956ae041be733a31cc2bcd82bced563c418d25d'
CANONICAL=P/'docs/development/C035/fixtures/computed.aud'
CANONICAL_SHA='ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
AUDITOR=PD/'source-snapshot/c070_computed_event_linked_audit.py'
FIXTURE=PD/'source-snapshot/c070_computed_event_fixture.py'
HOST=P/'artifacts/build-C058-03/host.exe';READER=P/'scripts/c058_event_reader.py'
HOST_SHA='7a420ff580146bb7484b53771897dcf158ea6fd02594b46688e0322a476cfa7e'
READER_SHA='c68c65b60743d066ade30c7a71e5e5c769acf6672a7faf4a114d89eb6bbf7063'
HELPERS=('c070_context_02.py','c070_qualify_02.py','c070_finish_02.py')
PARENT='4e76733125d7ece87c749d7211a7be8fd313ead1';EXPECTED_RESET=1793135604;GIT_CAP=32*1024**2
HOLDS={'source_area':8*1024**2,'build':1024**3,'temporary':256*1024**2,
       'aggregate_output':32*1024**2,'source_copies':4*1024**2,'roadmap':128*1024}
PARENT_CONTEXT_SHA='37d9676c9d4b2e109678b7497ce0090f66cc122591db0dd3d1419cf6156113d5'
PARENT_FREEZE_SHA='395d668ce045b051fad61151798e30fde767480500137da8181ce4be701d30d8'
PARENT_REVIEW_SHA='43b2ddfe7919c5d919c7abb09bb169101459cf787d99ddef16ba79649ed5f2d5'
assert all(type(value) is str and len(value)==64 and all(char in '0123456789abcdef' for char in value)
    for name,value in list(globals().items()) if name.endswith('_SHA')), 'all declared SHA literals must be64 lowercase hexadecimal digits'
_prior=None

def extended(path):
    path=Path(path)
    return path if str(path).startswith('\\\\?\\') else Path('\\\\?\\'+str(path.absolute()))
def sha(path):return hashlib.sha256(extended(path).read_bytes()).hexdigest()
def read(path):return json.loads(extended(path).read_text(encoding='utf-8'))
def write(path,data):
    path=Path(path);path.parent.mkdir(parents=True,exist_ok=True)
    with path.open('xb') as out:out.write(data)
def save(path,row):write(path,(json.dumps(row,indent=2,sort_keys=True)+'\n').encode())

def legacy():
    global _prior
    path=OLDH/'c069_context_01.py';assert sha(path)==PARENT_CONTEXT_SHA
    if _prior is None:
        previous=list(sys.path);name='c069_context_01'
        try:
            sys.path.insert(0,str(OLDH))
            if name in sys.modules:assert Path(sys.modules[name].__file__).resolve()==path.resolve()
            spec=importlib.util.find_spec(name);assert spec and Path(spec.origin).resolve()==path.resolve()
            _prior=importlib.import_module(name);assert Path(_prior.__file__).resolve()==path.resolve()
        finally:sys.path[:]=previous
    return _prior

def git(*args):return legacy().git(*args)
def inventory(path):return legacy().inventory(path)
def measure(roots):return legacy().measure(roots)
def disk():return legacy().disk()
def parent_path(path):
    path=Path(path)
    return H/'source-parent/ROADMAP.md' if path.resolve()==(P/'ROADMAP.md').resolve() and (H/'source-parent/ROADMAP.md').exists() else path
def history():return {str(root):inventory(root) for root in (OLDH,OLDPD,OLDA)}

def parent_guard():
    # Check the declared listing pin against the accepted parent's receipt and
    # actual bytes before loading the more expensive immutable history chain.
    receipt=read(OLDA/'RECEIPT_01.json')
    assert receipt['status']=='C069_FINITE_COMPUTED_MACHINE_ADMISSION_PASS'
    assert receipt['artifacts']['positive/objdump.stdout']==LISTING_SHA==sha(LISTING), 'exact parent receipt/physical listing pin'
    # Preserve the narrow older chain; its primary ownership/HEAD guard belongs
    # to C069 and must not be invoked after creating the C070 namespace.
    legacy().parent_guard()
    assert sha(OLDH/'FINAL_REVIEW_01.json')==PARENT_REVIEW_SHA
    review=read(OLDH/'FINAL_REVIEW_01.json');assert review['status']=='C069_FINAL_REVIEW_ACCEPTED'
    assert review['git']['head']==PARENT
    bindings=review['bindings']
    for key,path in (('final_check_sha256',OLDH/'FINAL_CHECK_01.json'),
        ('checkpoint_sha256',OLDH/'CHECKPOINT_01.json'),('closure_sha256',OLDH/'CLOSURE_01.json'),
        ('source_freeze_sha256',OLDH/'SOURCE_FREEZE_01.json'),
        ('source_acceptance_sha256',OLDPD/'SOURCE_ACCEPTANCE_01.json'),
        ('retained_verification_sha256',OLDH/'VERIFICATION_01.json'),
        ('data_review_sha256',OLDPD/'DATA_REVIEW_01.md'),
        ('resource_data_review_sha256',OLDPD/'RESOURCE_DATA_REVIEW_01.md'),
        ('upstream_record_sha256',OLDH/'UPSTREAM_01.json')):
        assert sha(path)==bindings[key],path
    assert sha(OLDH/'SOURCE_FREEZE_01.json')==PARENT_FREEZE_SHA
    pins=read(OLDH/'SOURCE_FREEZE_01.json')['sources'];assert len(pins)==1065
    for path,wanted in pins.items():assert sha(path)==wanted,path
    closure=read(OLDH/'CLOSURE_01.json')
    assert closure['members']==len(closure['archive_member_sources'])==285 and len(closure['archive_copies'])==3
    for path,wanted in closure['archive_copies'].items():assert sha(path)==wanted,path
    for row in closure['archive_member_sources'].values():assert sha(parent_path(row['path']))==row['sha256'],row['path']
    for path,wanted in ((OBJECT,OBJECT_SHA),(LISTING,LISTING_SHA),(MACHINE,MACHINE_SHA),
                        (CANONICAL,CANONICAL_SHA),(HOST,HOST_SHA),(READER,READER_SHA)):
        assert sha(path)==wanted,path
    if (H/'BASELINE_01.json').exists():
        baseline=read(H/'BASELINE_01.json')
        assert history()==baseline['c069_history'],'C069 historical scope changed'
        assert sha(H/'source-parent/ROADMAP.md')==baseline['parent_roadmap_sha256']
    assert not any(path.exists() for path in (BUILD,TEMP,SOURCE,NATIVE))

def resource():
    # C068/C069 measurements contain no old primary-ownership guard. Reuse the
    # charged holds once, adding C070's actual files to those same envelopes.
    prior=legacy().resource();sample=disk()
    assert prior['required_free_c_bytes']==111062845367 and prior['required_free_d_bytes']==4294967296
    assert sample['free_c_bytes']>=111062845367 and sample['free_d_bytes']>=4294967296
    older=legacy().base()
    roots={'c068_records':str(older.H),'c068_docs':str(older.PD),
        'c068_failed_artifacts':str(P/'artifacts/checkpoint-C068-01'),
        'c068_artifacts':str(P/'artifacts/checkpoint-C068-02'),
        'c069_records':str(OLDH),'c069_docs':str(OLDPD),'c069_artifacts':str(OLDA),
        'records':str(H),'docs':str(PD),'artifacts':str(A)}
    output=measure(roots)
    copies=sum(path.stat().st_size for root in (older.H,older.PD,OLDH,OLDPD,H,PD)
        for path in root.rglob('*') if path.is_file() and path.suffix.lower() in ('.py','.rs'))
    assert output['total_file_bytes']<=HOLDS['aggregate_output'] and copies<=HOLDS['source_copies']
    assert (P/'ROADMAP.md').stat().st_size<=HOLDS['roadmap']
    for key,cap in (('source_area','source_area'),('build','build'),('temporary','temporary')):
        assert prior[key]['total_file_bytes']<=HOLDS[cap]
    assert prior['oldest_git_cap_bytes']==GIT_CAP and prior['oldest_git_growth_bytes']<=GIT_CAP
    assert not any(path.exists() for path in (BUILD,TEMP,SOURCE,NATIVE))
    return {'resources_eligible':True,'context':sample,'prior':prior,'shared_c068_holds_c':HOLDS,
        'additional_holds_c':{},'additional_git_cap_bytes':0,'additional_git_hold_bytes':0,
        'required_free_c_bytes':111062845367,'required_free_d_bytes':4294967296,
        'aggregate':output,'source_copy_bytes':copies,'source_area':prior['source_area'],
        'build':prior['build'],'temporary':prior['temporary'],'oldest_git_cap_bytes':GIT_CAP,
        'oldest_git_growth_bytes':prior['oldest_git_growth_bytes'],'all_prior_holds_and_effective_caps_retained':True,
        'c068_c069_c070_share_existing_caps':True,'remaining_percentage_floor':None,
        'generated_dsp_execution_authorized':False,'new_build_source_temp_or_native_root':False,
        'reservation_created':False,'allocated_blocks_or_peak_measured':False}

def guard():
    parent_guard()
    expected=read(H/'CHECKPOINT_01.json')['primary_head'] if (H/'CHECKPOINT_01.json').exists() else PARENT
    assert git('rev-parse','HEAD')==expected
    own=lambda path:path=='ROADMAP.md' or path.startswith('docs/development/C070/')
    assert all(path=='CODEX HANDOFF.md' or own(path) for path in git('diff','--name-only').splitlines())
    assert all(own(path) for path in git('ls-files','--others','--exclude-standard').splitlines())
    staged=git('diff','--cached','--name-only').splitlines()
    assert not staged or (H/'CHECKPOINT_CLAIM_01.json').exists();assert all(own(path) for path in staged)
    if (H/'BASELINE_01.json').exists():assert sha(P/'CODEX HANDOFF.md')==read(H/'BASELINE_01.json')['handoff_sha256']

def intake():
    assert not (H/'BASELINE_01.json').exists() and not any(path.exists() for path in (A,BUILD,TEMP,SOURCE,NATIVE))
    parent_guard();assert git('rev-parse','HEAD')==PARENT and git('diff','--name-only')=='CODEX HANDOFF.md'
    assert git('diff','--cached','--name-only')==''
    before=resource()
    write(H/'source-parent/ROADMAP.md',(P/'ROADMAP.md').read_bytes())
    closure=read(OLDH/'CLOSURE_01.json')
    for path,wanted in closure['archive_copies'].items():
        assert sha(path)==wanted
        with zipfile.ZipFile(extended(path)) as archive:
            names=archive.namelist();assert archive.testzip() is None
            assert len(names)==len(set(names))==len({name.casefold() for name in names})==285
            assert set(names)==set(closure['archive_member_sources'])
            for name,row in closure['archive_member_sources'].items():
                assert archive.read(name)==extended(parent_path(row['path'])).read_bytes(),name
    save(H/'BASELINE_01.json',{'parent':PARENT,'c069_history':history(),
        'parent_roadmap_sha256':sha(H/'source-parent/ROADMAP.md'),'handoff_sha256':sha(P/'CODEX HANDOFF.md'),
        'parent_final_review_sha256':PARENT_REVIEW_SHA,'parent_source_freeze_sha256':PARENT_FREEZE_SHA,
        'parent_pins':1065,'parent_archive_members':285,'parent_archive_copies':3,
        'shared_c068_holds_and_caps':True,'additional_holds_c':{},'additional_git_cap_bytes':0,
        'oldest_git_cap_bytes':GIT_CAP,'resources_before_allocation':before,
        'generated_dsp_links':0,'generated_dsp_executions':0})
    guard();save(H/'RESOURCE_INTAKE_01.json',resource())
    print('C070 exact C069 history retained; original capacity envelope shared, no build/temp/native roots')

if __name__=='__main__':intake()
