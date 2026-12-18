#!/usr/bin/env python3
"""Check the owned model pin against the crate manifests and lock."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent


def load(path):
    return json.loads(path.read_text())


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require_hash(value, size, label):
    if not isinstance(value, str) or not re.fullmatch(f'[0-9a-f]{{{size}}}', value):
        raise ValueError(f'{label} needs a full immutable {size}-digit hash')


def check_model(root=ROOT):
    pin = load(root/'pins/model.json')
    if pin['version'] != 2 or pin['implementation'] != 'oracle-owned-crates':
        raise ValueError('unsupported model pin format')
    if type(pin['schema_version']) is not int or pin['schema_version'] < 1:
        raise ValueError('model schema must be a positive integer')
    origin = pin['extracted_from']
    require_hash(origin['revision'], 40, 'extraction revision')
    if not origin['repository'].startswith('https://github.com/'):
        raise ValueError('extraction source must use public HTTPS')
    manifest = tomllib.loads((root/'Cargo.toml').read_text())
    if manifest.get('patch') or manifest.get('replace'):
        raise ValueError('the model must use owned crates without overrides')
    if set(pin['packages']) != {'oracle-ir', 'oracle-ir-contract'}:
        raise ValueError('owned model package identities are incomplete')
    lock = tomllib.loads((root/'Cargo.lock').read_text())
    if any(p['name'] in {'mtgish-ast', 'mtgish-ir', 'rust_syntax'} for p in lock['package']):
        raise ValueError('owned model must not depend on MTGish packages')
    for name, package in pin['packages'].items():
        path = package['path']
        if path != f'crates/{name}':
            raise ValueError('owned model path differs from its package identity')
        wanted = {'path': path, 'version': package['version']}
        if manifest['dependencies'].get(name) != wanted:
            raise ValueError('Cargo dependency differs from the owned model pin')
        crate = tomllib.loads((root/path/'Cargo.toml').read_text())
        if crate.get('patch') or crate.get('replace'):
            raise ValueError('the model must use owned crates without overrides')
        if (crate['package']['name'] != name
                or crate['package']['version'] != package['version']):
            raise ValueError('owned model manifest identity differs')
        records = [p for p in lock['package'] if p['name'] == name]
        if (len(records) != 1 or records[0].get('source')
                or records[0]['version'] != package['version'] or 'replace' in records[0]):
            raise ValueError(f'Cargo.lock differs from the owned {name}')
    return pin


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('check')
    parser.parse_args()
    model = check_model()
    print(f"owned model schema {model['schema_version']}; extracted from {model['extracted_from']['revision']}")

if __name__ == '__main__':
    try:
        main()
    except (ValueError, KeyError, OSError) as error:
        sys.exit(str(error))
