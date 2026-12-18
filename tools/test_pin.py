"""Model provenance checks must reject drift."""
import json
from pathlib import Path
import shutil
import tempfile
import unittest

import pin


class PinTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        shutil.copytree(pin.ROOT/'crates', self.root/'crates')
        for name in ('pins/model.json', 'Cargo.toml', 'Cargo.lock'):
            path = self.root/name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(pin.ROOT/name, path)
        self.model_version = json.loads((self.root/'pins/model.json').read_text())['packages']['oracle-ir']['version']

    def edit(self, name, mutate):
        path = self.root/name
        value = json.loads(path.read_text())
        mutate(value)
        path.write_text(json.dumps(value))

    def test_checked_in_model_is_consistent(self):
        pin.check_model(self.root)

    def test_model_manifest_and_lock_cannot_drift(self):
        self.edit('pins/model.json', lambda p: p['packages']['oracle-ir'].update(version=self.model_version+'-drift'))
        with self.assertRaisesRegex(ValueError, 'dependency differs'):
            pin.check_model(self.root)

    def test_rejects_local_model_override(self):
        path = self.root/'Cargo.toml'
        path.write_text(path.read_text()+'\n[patch.crates-io]\nserde = { path = "elsewhere" }\n')
        with self.assertRaisesRegex(ValueError, 'without overrides'):
            pin.check_model(self.root)

    def test_rejects_lock_identity_drift(self):
        path = self.root/'Cargo.lock'
        original = f'name = "oracle-ir"\nversion = "{self.model_version}"'
        self.assertIn(original, path.read_text())
        text = path.read_text().replace(original,
                                        f'name = "oracle-ir"\nversion = "{self.model_version}-drift"')
        path.write_text(text)
        with self.assertRaisesRegex(ValueError, 'Cargo.lock differs'):
            pin.check_model(self.root)

    def test_rejects_mtgish_dependency_reintroduction(self):
        path = self.root/'Cargo.lock'
        path.write_text(path.read_text()+'\n[[package]]\nname = "mtgish-ast"\nversion = "0.1.0"\n')
        with self.assertRaisesRegex(ValueError, 'must not depend on MTGish'):
            pin.check_model(self.root)


if __name__ == '__main__':
    unittest.main()
