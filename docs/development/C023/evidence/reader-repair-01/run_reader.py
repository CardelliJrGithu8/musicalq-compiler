"""Frozen read-only Windows path-view amendment to the unchanged C023 reader."""
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[5]
HERE = Path(__file__).resolve().parent
ORIGINAL = ROOT/'docs/development/C023/evidence/independent_reader.py'
VALIDATION = ROOT/'docs/development/C023/evidence/validation.json'
ORIGINAL_SHA = 'aca97fc9396bd5f88b904ebebc541bb8a6d373e101d329a505ec42f300e98fea'
VALIDATION_SHA = '24b803529498252457d1acf494c0f9004be264635d7609d58b77e48e50f8d8aa'


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def canonical_path(value):
    text = str(value)
    if text.startswith('\\\\?\\'):
        text = text[4:]
        need(re.match(r'^[A-Za-z]:\\', text) is not None, 'unsupported extended device/UNC path')
    else:
        need(not text.startswith('\\\\') and not text.startswith('\\??\\'), 'unsupported device/UNC path')
    path = Path(text)
    need(not path.drive.startswith('\\\\'), 'unsupported parsed Windows device/UNC path')
    return (path if path.is_absolute() else ROOT/path).resolve()


def path_controls(module):
    local = ROOT/'docs/development/C023/declaration.json'
    extended = '\\\\?\\'+str(local)
    need(canonical_path(extended) == local.resolve(), 'ordinary/extended local-drive control')
    unsupported = ('\\\\?\\C:relative', '\\\\?\\C:/relative', '\\\\?\\UNC\\server\\share',
                   '\\\\.\\PhysicalDrive0', '\\\\server\\share\\file', '\\??\\C:\\file',
                   '//server/share/file', '//?/UNC/server/share/file', '//./PhysicalDrive0')
    for value in unsupported:
        try:
            canonical_path(value)
        except ValueError:
            pass
        else:
            raise ValueError('unsupported path control did not reject: '+value)
    evidence = module.Evidence()
    for path, confined in (('\\\\?\\'+str(ROOT.parent/'c023-outside-workspace.txt'), None),
                           (extended, ROOT/'artifacts/development-C023/attempt-01/verify')):
        try:
            evidence.read(path, confined=confined)
        except ValueError:
            pass
        else:
            raise ValueError('unchanged workspace/run confinement control did not reject')
    return dict(status='C023_EXTENDED_PATH_CONTROLS_PASS', controls=12)


def main():
    need(len(sys.argv) == 2 and re.fullmatch(r'[0-9a-f]{64}', sys.argv[1]) is not None,
         'supply explicit root-accepted freeze SHA256')
    expected_freeze = sys.argv[1]
    freeze_path = HERE/'freeze.json'
    need(digest(freeze_path) == expected_freeze, 'amendment freeze identity differs')
    freeze = json.loads(freeze_path.read_bytes())
    need((freeze['schema'], freeze['decision'], freeze['status']) ==
         (1, 'C023', 'C023_READ_ONLY_READER_AMENDMENT_SOURCE_ACCEPTED'), 'amendment is not source-accepted')
    need(freeze['original_reader_sha256'] == ORIGINAL_SHA and freeze['validation_sha256'] == VALIDATION_SHA,
         'amendment original identities differ')
    need(digest(ORIGINAL) == ORIGINAL_SHA and digest(VALIDATION) == VALIDATION_SHA,
         'original frozen reader or producer changed')
    files = freeze['files']
    need(files[Path(__file__).resolve().relative_to(ROOT).as_posix()] == digest(__file__),
         'executed wrapper not in accepted freeze')
    for name, expected in files.items():
        path = canonical_path(name)
        need(path.is_relative_to(ROOT) and digest(path) == expected, 'amendment input identity differs')
    review = (HERE/'pre-use-review.md').read_bytes()
    need(b'C023_READ_ONLY_READER_AMENDMENT_SOURCE_ACCEPTED' in review, 'amendment source review marker absent')
    spec = importlib.util.spec_from_file_location('c023_original_frozen_reader', ORIGINAL)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    read_original = module.Evidence.read
    init_original = module.Evidence.__init__

    def read_normalized(self, path, expected_sha=None, confined=None, external_tool=False):
        return read_original(self, canonical_path(path), expected_sha,
                             None if confined is None else canonical_path(confined), external_tool)

    def init_bound(self):
        init_original(self)
        for name, expected in files.items():
            self.read(name, expected)
        self.read(freeze_path, expected_freeze)

    module.Evidence.read = read_normalized
    module.Evidence.__init__ = init_bound
    controls = path_controls(module)
    sys.argv = [str(ORIGINAL)]
    module.main()
    receipt = dict(schema=1, decision='C023', status='C023_READ_ONLY_READER_AMENDMENT_PASS',
                   freeze_sha256=expected_freeze, original_reader_sha256=ORIGINAL_SHA,
                   executed_wrapper_sha256=digest(__file__), validation_sha256=VALIDATION_SHA,
                   independent_review_sha256=digest(VALIDATION.parent/'independent-review.json'),
                   path_controls=controls,
                   scope='local-drive extended-path view only; unchanged confinement, raw-byte identities, numerical and timing gates',
                   no_native_or_producing_rerun=True)
    with (HERE/'run-receipt.json').open('x', encoding='utf-8', newline='\n') as stream:
        stream.write(json.dumps(receipt, indent=2)+'\n')
    print(json.dumps(receipt))


if __name__ == '__main__':
    main()
