import hashlib
import importlib.util
import json
import os
from pathlib import Path
import unittest

P = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location('_toolchain_inventory_controls', P / 'scripts/toolchain_inventory.py')
INVENTORY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INVENTORY)
H = (Path(os.environ['MUSICALQ_TEST_ARTIFACT_ROOT']) / 'toolchain-inventory-controls'
     if os.environ.get('MUSICALQ_TEST_ARTIFACT_ROOT') else P / 'artifacts/development-C104/toolchain-inventory-controls-01')


class InventoryControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        H.mkdir(parents=True)

    def setup_case(self, name):
        root = H / name
        root.mkdir()
        for directory in ('scripts', 'src', 'sdk'):
            (root / directory).mkdir()
        (root / 'Cargo.toml').write_text('[package]\nname="fixture"\nversion="0.1.0"\n[dependencies]\nmusicalqlang={git="file:///local/frontend",rev="' + 'a' * 40 + '"}\n', encoding='utf-8')
        (root / 'Cargo.lock').write_text('version=4\n[[package]]\nname="musicalqlang"\nversion="0.1.0"\nsource="git+file:///local/frontend?rev=' + 'a' * 40 + '#' + 'a' * 40 + '"\n', encoding='utf-8')
        (root / 'rust-toolchain.toml').write_text('[toolchain]\nchannel="1.90.0"\ntargets=["x86_64-pc-windows-msvc"]\n', encoding='utf-8')
        (root / 'scripts/env.ps1').write_text('$env:PATH="fixture"\n', encoding='utf-8')
        (root / 'scripts/provision_frontend.py').write_text('PIN="' + 'b' * 40 + '"\nraise RuntimeError("must never execute this helper")\n', encoding='utf-8')
        (root / 'src/artifact.rs').write_text('fn fixture() {}\n', encoding='utf-8')
        (root / 'src/host.rs').write_text('fn fixture() {}\n', encoding='utf-8')
        tool = root / 'rustc.exe'
        tool.write_bytes(b'INERT NONEXECUTABLE FIXTURE\n')
        reference = {'tools': {str(tool): hashlib.sha256(tool.read_bytes()).hexdigest()},
            'environment': {'LIB': str(root / 'sdk')}}
        path = root / 'freeze.json'
        path.write_text(json.dumps(reference), encoding='utf-8')
        return root, tool, path

    def collect(self, root, reference):
        return INVENTORY.collect(root, reference, hashlib.sha256(reference.read_bytes()).hexdigest())

    def path_case(self, name):
        root, tool, reference = self.setup_case(name)
        (root / 'Cargo.toml').write_text('[package]\nname="fixture"\nversion="0.1.0"\n'
            '[package.metadata.musicalqlang]\nrevision="' + 'a' * 40 + '"\nexport-manifest-sha256="' + 'c' * 64 +
            '"\nsource-content-id="' + 'd' * 64 + '"\nexport-path="vendor/frontend"\n'
            '[dependencies]\nmusicalqlang={path="vendor/frontend/crate"}\n', encoding='utf-8')
        (root / 'Cargo.lock').write_text('version=4\n[[package]]\nname="musicalqlang"\nversion="0.1.0"\n', encoding='utf-8')
        crate = root / 'vendor/frontend/crate'
        crate.mkdir(parents=True)
        (crate / 'Cargo.toml').write_text('[package]\nname="musicalqlang"\nversion="0.1.0"\n', encoding='utf-8')
        # The collector must neither import payload code nor need the complete export.
        (crate / 'build.rs').write_text('THIS IS AN INERT, INVALID RUST FIXTURE\n', encoding='utf-8')
        return root, tool, reference

    def test_identity_match_is_metadata_only(self):
        root, _, reference = self.setup_case('identity-match')
        result = self.collect(root, reference)
        self.assertEqual(result['schema'], 'musicalq.toolchain-inventory.v1')
        self.assertEqual(result['tools'][0]['status'], 'identity_matches_reference')
        self.assertEqual(result['commands_executed'], 0)
        self.assertIs(result['execution_admission'], False)
        self.assertEqual(result['ci']['execution'], 'not_checked')

    def test_missing_tool_is_explicit(self):
        root, _, reference = self.setup_case('missing-tool')
        value = json.loads(reference.read_bytes())
        value['tools'] = {str(root / 'absent.exe'): 'c' * 64}
        reference.write_text(json.dumps(value), encoding='utf-8')
        result = self.collect(root, reference)
        self.assertEqual(result['tools'][0]['status'], 'missing')
        self.assertIs(result['execution_admission'], False)

    def test_changed_tool_bytes_mismatch(self):
        root, tool, reference = self.setup_case('tool-mismatch')
        tool.write_bytes(b'CHANGED INERT BYTES')
        self.assertEqual(self.collect(root, reference)['tools'][0]['status'], 'identity_mismatch')

    def test_wrong_reference_digest_refuses(self):
        root, _, reference = self.setup_case('reference-mismatch')
        with self.assertRaises(ValueError):
            INVENTORY.collect(root, reference, '0' * 64)

    def test_duplicate_reference_key_refuses(self):
        root, _, reference = self.setup_case('duplicate-json')
        original = reference.read_text(encoding='utf-8')
        reference.write_text(original[:-1] + ',"probe":0,"probe":1}', encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'duplicate JSON key'):
            self.collect(root, reference)

    def test_nonfinite_reference_refuses(self):
        root, _, reference = self.setup_case('nonfinite-json')
        original = reference.read_text(encoding='utf-8')
        reference.write_text(original[:-1] + ',"probe":NaN}', encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'Nonfinite JSON token'):
            self.collect(root, reference)

    def test_old_provisioner_pin_is_not_current_bootstrap(self):
        root, _, reference = self.setup_case('historical-provisioner')
        result = self.collect(root, reference)
        self.assertEqual(result['project']['frontend_revision'], 'a' * 40)
        self.assertIs(result['project']['frontend_lock_matches'], True)
        self.assertEqual(result['project']['provision_frontend_pin'], 'b' * 40)
        self.assertIs(result['project']['provision_pin_matches_current'], False)
        self.assertEqual(result['project']['dependency_source_kind'], 'local_file_git')
        self.assertEqual(result['project']['lock_frontend_revision'], 'a' * 40)
        self.assertIsNone(result['project']['private_relative_export'])

    def test_private_path_observes_declaration_and_local_lock_without_provenance_claim(self):
        root, _, reference = self.path_case('private-path')
        result = self.collect(root, reference)
        project = result['project']
        path = project['private_relative_export']
        self.assertEqual(project['dependency_source_kind'], 'private_relative_export')
        self.assertEqual(project['frontend_revision'], 'a' * 40)
        self.assertIsNone(project['lock_frontend_revision'])
        self.assertIsNone(project['frontend_lock_matches'])
        self.assertEqual(path['canonical_relative_dependency_path'], 'vendor/frontend/crate')
        self.assertEqual(path['export_manifest_sha256'], 'c' * 64)
        self.assertEqual(path['source_content_id'], 'd' * 64)
        self.assertIs(path['declaration_matches'], True)
        self.assertIs(path['local_lock_package_matches'], True)
        self.assertEqual(path['package_source_integrity'], 'not_checked')
        self.assertEqual(path['cargo_dependency_resolution'], 'not_checked')
        self.assertIs(path['qualified_verifier_executed'], False)
        self.assertIs(project['provision_pin_matches_current'], False)
        self.assertEqual(result['commands_executed'], 0)
        self.assertIs(result['execution_admission'], False)

    def test_path_metadata_mismatch_does_not_classify_supported_export(self):
        root, _, reference = self.path_case('path-mismatch')
        cargo = root / 'Cargo.toml'
        cargo.write_text(cargo.read_text().replace('export-path="vendor/frontend"', 'export-path="vendor/other"'), encoding='utf-8')
        project = self.collect(root, reference)['project']
        self.assertEqual(project['dependency_source_kind'], 'other_or_undeclared')
        self.assertIs(project['private_relative_export']['declaration_matches'], False)
        self.assertIsNone(project['frontend_lock_matches'])

    def test_noncanonical_path_and_invalid_metadata_stay_unqualified(self):
        for index, (old, new) in enumerate((('vendor/frontend/crate', 'vendor/../frontend/crate'),
            ('vendor/frontend/crate', 'vendor//frontend/crate'), ('a' * 40, 'A' * 40), ('c' * 64, 'wrong'),
            ('path="vendor/frontend/crate"', 'path=1979-05-27'))):
            with self.subTest(index=index):
                root, _, reference = self.path_case('invalid-path-' + str(index))
                cargo = root / 'Cargo.toml'
                cargo.write_text(cargo.read_text().replace(old, new), encoding='utf-8')
                project = self.collect(root, reference)['project']
                self.assertEqual(project['dependency_source_kind'], 'other_or_undeclared')
                self.assertIs(project['private_relative_export']['declaration_matches'], False)
                json.dumps(project)  # Even unsupported TOML date values must remain reportable.

    def test_local_lock_mismatch_and_git_source_do_not_invent_revision_proof(self):
        for name, value in (('version', 'version=4\n[[package]]\nname="musicalqlang"\nversion="0.2.0"\n'),
            ('git', 'version=4\n[[package]]\nname="musicalqlang"\nversion="0.1.0"\nsource="git+file:///other?rev=' + 'a' * 40 + '#' + 'a' * 40 + '"\n')):
            with self.subTest(case=name):
                root, _, reference = self.path_case('path-lock-' + name)
                (root / 'Cargo.lock').write_text(value, encoding='utf-8')
                project = self.collect(root, reference)['project']
                self.assertIs(project['private_relative_export']['local_lock_package_matches'], False)
                self.assertIsNone(project['lock_frontend_revision'])
                self.assertIsNone(project['frontend_lock_matches'])

    def test_lock_pin_mismatch_is_explicit(self):
        root, _, reference = self.setup_case('lock-mismatch')
        path = root / 'Cargo.lock'
        path.write_text(path.read_text().replace('a' * 40, 'd' * 40), encoding='utf-8')
        self.assertIs(self.collect(root, reference)['project']['frontend_lock_matches'], False)

    def test_foreign_repository_with_same_revision_is_not_match(self):
        root, _, reference = self.setup_case('lock-source-mismatch')
        path = root / 'Cargo.lock'
        path.write_text(path.read_text().replace('file:///local/frontend', 'file:///different/frontend'), encoding='utf-8')
        self.assertIs(self.collect(root, reference)['project']['frontend_lock_matches'], False)

    def test_missing_target_is_not_declared_supported(self):
        root, _, reference = self.setup_case('no-target')
        (root / 'rust-toolchain.toml').write_text('[toolchain]\nchannel="1.90.0"\n', encoding='utf-8')
        self.assertIsNone(self.collect(root, reference)['target']['first_declared_supported_target'])

    def test_no_ci_config_does_not_assess_service(self):
        root, _, reference = self.setup_case('no-ci')
        ci = self.collect(root, reference)['ci']
        self.assertIs(ci['repository_configuration_present'], False)
        self.assertEqual(ci['service_access'], 'not_checked')
        self.assertEqual(ci['execution'], 'not_checked')

    def test_workflow_presence_does_not_claim_ci_success(self):
        root, _, reference = self.setup_case('workflow-present')
        folder = root / '.github/workflows'
        folder.mkdir(parents=True)
        (folder / 'fixture.yml').write_text('name: inert fixture\njobs: {}\n', encoding='utf-8')
        ci = self.collect(root, reference)['ci']
        self.assertIs(ci['repository_configuration_present'], True)
        self.assertEqual(ci['service_access'], 'not_checked')
        self.assertEqual(ci['execution'], 'not_checked')

    def test_tool_directory_is_not_executable_file(self):
        root, _, reference = self.setup_case('tool-directory')
        value = json.loads(reference.read_bytes())
        value['tools'] = {str(root / 'sdk'): 'c' * 64}
        reference.write_text(json.dumps(value), encoding='utf-8')
        self.assertEqual(self.collect(root, reference)['tools'][0]['status'], 'not_plain')

    def test_missing_sdk_directory_is_not_functionality_claim(self):
        root, _, reference = self.setup_case('missing-sdk')
        value = json.loads(reference.read_bytes())
        value['environment']['LIB'] = str(root / 'uninstalled-sdk')
        reference.write_text(json.dumps(value), encoding='utf-8')
        result = self.collect(root, reference)
        self.assertEqual(result['sdk']['LIB_directories'][0]['status'], 'missing')
        self.assertEqual(result['sdk']['functionality'], 'not_checked')
        self.assertIs(result['execution_admission'], False)

    def test_relative_sdk_path_is_not_invented_from_cwd(self):
        root, _, reference = self.setup_case('relative-sdk')
        value = json.loads(reference.read_bytes())
        value['environment']['LIB'] = 'not-an-absolute-sdk'
        reference.write_text(json.dumps(value), encoding='utf-8')
        with self.assertRaises(ValueError):
            self.collect(root, reference)

    def test_report_writer_never_overwrites(self):
        root, _, reference = self.setup_case('exclusive-report')
        report = self.collect(root, reference)
        output = root / 'report.json'
        INVENTORY.write_report(output, report)
        before = output.read_bytes()
        with self.assertRaises(FileExistsError):
            INVENTORY.write_report(output, {'replacement': True})
        self.assertEqual(output.read_bytes(), before)

    def test_oversized_report_refuses_before_creation(self):
        root, _, _ = self.setup_case('oversized-report')
        output = root / 'oversized.json'
        with self.assertRaises(ValueError):
            INVENTORY.write_report(output, {'oversize': 'x' * (1024**2 + 1)})
        self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()
