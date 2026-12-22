"""Verified incremental release evidence and fast-release orchestration tests."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import release_fast as fast
import releases


class ReleaseFastTests(unittest.TestCase):
    def setUp(self):
        clean = {k: v for k, v in os.environ.items() if not k.startswith('ORACLE_GRAMMAR_')}
        environment = patch.dict(os.environ, clean, clear=True)
        environment.start()
        self.addCleanup(environment.stop)
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root/'repo'
        self._init_repo(self.repo)

    def _init_repo(self, root):
        files = {
            'Cargo.toml': '[package]\nname = "oracle-ir-grammar"\nversion = "0.25.2"\n',
            'Cargo.lock': (
                'version = 4\n\n'
                '[[package]]\nname = "oracle-ir"\nversion = "0.18.0"\n\n'
                '[[package]]\nname = "oracle-ir-grammar"\nversion = "0.25.2"\n'
            ),
            'crates/oracle-ir/Cargo.toml': '[package]\nname = "oracle-ir"\nversion = "0.18.0"\n',
            'crates/oracle-ir/src/lib.rs': 'pub struct Card;\n',
            'crates/oracle-ir-contract/Cargo.toml': '[package]\nname = "oracle-ir-contract"\nversion = "0.20.0"\n',
            'crates/oracle-ir-contract/src/lib.rs': 'pub fn check() {}\n',
            'pins/model.json': json.dumps({'schema_version': 241}),
            '.cargo/config.toml': '[build]\njobs = 2\n',
            'rust-toolchain.toml': '[toolchain]\nchannel = "1.98.0"\n',
            'src/lib.rs': 'pub fn parse() {}\n',
            'grammar/lexical.ebnf': 'word ::= "a"\n',
            'grammar/print-model.txt': 'model\n',
            'grammar/print-weights.txt': 'weights\n',
            'grammar/syntax/card.ebnf': 'card ::= "draw"\n',
        }
        for rel, content in files.items():
            path = root/rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
        subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
        subprocess.run(['git', 'config', 'user.name', 'Test'], cwd=root, check=True)
        subprocess.run(['git', 'config', 'user.email', 'test@example.invalid'], cwd=root, check=True)
        subprocess.run(['git', 'add', '.'], cwd=root, check=True)
        subprocess.run(['git', 'commit', '-qm', 'initial'], cwd=root, check=True)

    def test_evaluator_identity_ignores_syntax_and_grammar_version_only(self):
        with patch.object(releases, 'run', side_effect=lambda *args, **_k: ' '.join(args)):
            baseline = fast.evaluator_identity(self.repo)
            # Syntax edits and grammar crate version bumps keep the same evaluator digest.
            (self.repo/'grammar/syntax/card.ebnf').write_text('card ::= "draw" | "scry"\n')
            (self.repo/'Cargo.toml').write_text(
                (self.repo/'Cargo.toml').read_text().replace('0.25.2', '0.25.3'))
            (self.repo/'Cargo.lock').write_text(
                (self.repo/'Cargo.lock').read_text().replace('0.25.2', '0.25.3'))
            self.assertEqual(fast.evaluator_identity(self.repo), baseline)

            # Any Rust, lexical, model, or dependency change invalidates the evaluator digest.
            for rel, edit in (
                ('src/lib.rs', 'pub fn parse() { let _ = 1; }\n'),
                ('crates/oracle-ir/src/lib.rs', 'pub struct Card(u8);\n'),
                ('grammar/lexical.ebnf', 'word ::= "b"\n'),
                ('Cargo.lock', (self.repo/'Cargo.lock').read_text().replace('0.18.0', '0.18.1')),
            ):
                original = (self.repo/rel).read_text()
                try:
                    (self.repo/rel).write_text(edit)
                    self.assertNotEqual(fast.evaluator_identity(self.repo), baseline, rel)
                finally:
                    (self.repo/rel).write_text(original)

    def test_evidence_recording_verification_and_selection(self):
        with patch.object(releases, 'run', side_effect=lambda *args, **_k: ' '.join(args)):
            evaluator = fast.evaluator_identity(self.repo)
        meta = releases.producer_identity(self.repo)
        receipt = self.root/'passes.jsonl'
        receipt.write_text('{"kind":"complete","passed":1}\n')
        evidence_root = self.root/'evidence'
        recorded = fast.record_evidence(
            evidence_root/'grammar-v0.25.2', meta, evaluator, receipt, self.repo/'grammar')
        manifest, saved_receipt, saved_grammar = fast.verify_evidence(recorded)
        self.assertEqual(manifest['tag'], 'grammar-v0.25.2')
        self.assertEqual(saved_receipt.read_text(), receipt.read_text())
        self.assertTrue((saved_grammar/'syntax/card.ebnf').is_file())

        selected = fast.select_evidence(evaluator, evidence_root=evidence_root)
        self.assertIsNotNone(selected)
        self.assertEqual(selected[0]['tag'], 'grammar-v0.25.2')

        changed_eval = {**evaluator, 'evaluator_sha256': '0'*64}
        self.assertIsNone(fast.select_evidence(changed_eval, evidence_root=evidence_root))
        with patch('sys.stderr'):
            self.assertIsNone(fast.select_evidence(changed_eval, explicit=recorded))

        # Tampering with either the receipt or grammar snapshot is rejected.
        saved_receipt.write_text('tampered\n')
        with self.assertRaisesRegex(ValueError, 'family receipt checksum mismatch'):
            fast.verify_evidence(recorded)
        saved_receipt.write_text(receipt.read_text())
        (saved_grammar/'syntax/card.ebnf').write_text('tampered\n')
        with self.assertRaisesRegex(ValueError, 'grammar snapshot checksum mismatch'):
            fast.verify_evidence(recorded)

    def test_sync_producer_reuses_path_and_rejects_uncommitted_tracked_edits(self):
        commit1 = releases.run('git', 'rev-parse', 'HEAD', cwd=self.repo)
        producer = self.root/'producer'
        fast.sync_producer(self.repo, producer, commit1)
        self.assertEqual(releases.run('git', 'rev-parse', 'HEAD', cwd=producer), commit1)
        # Untracked local notes in main checkout are allowed; tracked edits are rejected.
        (self.repo/'notes.md').write_text('untracked\n')
        self.assertEqual(fast.resolve_release_commit(self.repo, 'grammar-v0.25.2'), commit1)
        (self.repo/'src/lib.rs').write_text('dirty\n')
        with self.assertRaisesRegex(ValueError, 'uncommitted tracked changes'):
            fast.resolve_release_commit(self.repo, 'grammar-v0.25.2')
        subprocess.run(['git', 'commit', '-qam', 'second'], cwd=self.repo, check=True)
        commit2 = releases.run('git', 'rev-parse', 'HEAD', cwd=self.repo)
        (producer/'stale-build-artifact').write_text('junk')
        fast.sync_producer(self.repo, producer, commit2)
        self.assertEqual(releases.run('git', 'rev-parse', 'HEAD', cwd=producer), commit2)
        self.assertFalse((producer/'stale-build-artifact').exists())

    def test_fast_release_passes_verified_reuse_flags_and_records_new_evidence(self):
        meta = releases.metadata(self.repo)
        evaluator = fast.evaluator_identity(self.repo)
        evidence_root = self.root/'evidence'
        prior_receipt = self.root/'prior.jsonl'
        prior_receipt.write_text('{"kind":"complete","passed":2}\n')
        fast.record_evidence(
            evidence_root/'grammar-v0.25.1', meta, evaluator, prior_receipt, self.repo/'grammar')

        commands = []
        real_run = subprocess.run

        def fake_run(command, **kwargs):
            if 'prepare' not in command:
                return real_run(command, **kwargs)
            commands.append((command, kwargs))
            rec_idx = command.index('--record-family-results') + 1
            Path(command[rec_idx]).write_text('{"kind":"complete","passed":2}\n')
            return subprocess.CompletedProcess(command, 0)

        out_root = self.root/'out'
        with patch.object(fast.subprocess, 'run', side_effect=fake_run), \
             patch.object(releases, 'verify'), patch('sys.stderr'):
            result = fast.fast_release(
                'grammar-v0.25.2',
                main_root=self.repo,
                out_root=out_root,
                producer_dir=self.root/'producer',
                evidence_root=evidence_root,
                source_cache=self.root/'source-cache',
                jobs=6,
                threads=12,
            )
        self.assertEqual(len(commands), 1)
        cmd, kwargs = commands[0]
        self.assertIn('prepare', cmd)
        self.assertIn('--verified-same-evaluator', cmd)
        self.assertIn('--record-family-traces', cmd)
        self.assertIn('--source-cache', cmd)
        self.assertEqual(kwargs['env']['CARGO_BUILD_JOBS'], '6')
        self.assertEqual(kwargs['env']['ORACLE_GRAMMAR_THREADS'], '12')
        self.assertEqual(kwargs['env']['CARGO_TARGET_DIR'], str(self.repo/'target'))
        manifest, _, _ = fast.verify_evidence(result['evidence'])
        self.assertEqual(manifest['tag'], 'grammar-v0.25.2')


if __name__ == '__main__':
    unittest.main()
