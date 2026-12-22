#!/usr/bin/env python3
"""Reproducible grammar packages and native face bundles; publication is explicit."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
import io
import json
import lzma
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import urllib.request
import urllib.error

ROOT = Path(__file__).resolve().parent.parent
PACKAGES = ('oracle-ir', 'oracle-ir-contract', 'oracle-ir-grammar')
MAX_CRATE_BYTES = 10 * 1024 * 1024
FACE_FEATURES = ('cli', 'embedded-grammar')
CODE_FEATURES = (*FACE_FEATURES, 'compiled-grammar')
RUNTIME_ASSET = 'grammar.table.xz'


def run(*args, cwd=ROOT, **kwargs):
    return subprocess.check_output(args, cwd=cwd, text=True, **kwargs).strip()


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024*1024), b''):
            value.update(chunk)
    return value.hexdigest()


def json_bytes(value):
    return (json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'))+'\n').encode()


def sha(value):
    if not isinstance(value, str) or not re.fullmatch('[0-9a-f]{64}', value):
        raise ValueError('expected a lowercase SHA-256')
    return value


def slug(value):
    if not isinstance(value, str) or not re.fullmatch('[A-Za-z0-9][A-Za-z0-9._-]{0,127}', value):
        raise ValueError('invalid release identity component')
    return value


def model_identity(root):
    manifests = [root/'crates'/p/'Cargo.toml' for p in PACKAGES[:-1]]+[root/'Cargo.toml']
    versions = {p: tomllib.loads(path.read_text())['package']['version'] for p, path in zip(PACKAGES, manifests)}
    pin = json.loads((root/'pins/model.json').read_text())
    return {'schema_version': pin['schema_version'], 'packages': versions}


def producer_identity(root, clean=True):
    if clean and run('git', 'status', '--porcelain', cwd=root):
        raise ValueError('release requires a clean checkout, including untracked files')
    commit = run('git', 'rev-parse', 'HEAD', cwd=root)
    model = model_identity(root)
    version = model['packages']['oracle-ir-grammar']
    if not re.fullmatch(r'\d+\.\d+\.\d+', version):
        raise ValueError('release version must be plain SemVer')
    inputs = {str(p.relative_to(root)): digest(p) for p in sorted((root/'grammar').rglob('*')) if p.is_file()}
    return {'grammar': {'crate': 'oracle-ir-grammar', 'version': version, 'commit': commit,
                        'inputs_sha256': hashlib.sha256(json_bytes(inputs)).hexdigest()},
            'grammar_inputs': inputs, 'model': model}


def metadata(root=ROOT, clean=True):
    return {**producer_identity(root, clean),
            'toolchain': {'rustc': run('rustc', '-V', cwd=root),
                          'cargo': run('cargo', '-V', cwd=root)}}


def unchanged(meta, root=ROOT):
    if metadata(root) != meta:
        raise ValueError('release checkout changed during artifact preparation')


def fresh(path):
    path = Path(path).resolve()
    path.mkdir(parents=True, exist_ok=False)
    return path


def finish(out, manifest):
    manifest['assets'] = {p.name: {'sha256': digest(p), 'bytes': p.stat().st_size}
                          for p in sorted(out.iterdir()) if p.is_file()}
    (out/'manifest.json').write_bytes(json_bytes(manifest))
    (out/'SHA256SUMS').write_text(''.join(f'{digest(p)}  {p.name}\n' for p in sorted(out.iterdir()) if p.is_file()))
    verify(out)


def verify(out):
    out = Path(out)
    manifest = json.loads((out/'manifest.json').read_text())
    sums = {}
    for line in (out/'SHA256SUMS').read_text().splitlines():
        checksum, name = line.split('  ', 1)
        if Path(name).name != name or name in sums:
            raise ValueError('invalid checksum asset name')
        if digest(out/name) != sha(checksum):
            raise ValueError(f'checksum mismatch: {name}')
        sums[name] = checksum
    if set(sums) != set(manifest['assets']) | {'manifest.json'}:
        raise ValueError('manifest/checksum inventory differs')
    if {p.name for p in out.iterdir()} != set(sums) | {'SHA256SUMS'}:
        raise ValueError('unlisted release assets')
    for name, asset in manifest['assets'].items():
        if sums[name] != sha(asset['sha256']) or (out/name).stat().st_size != asset['bytes']:
            raise ValueError(f'manifest asset mismatch: {name}')
    return manifest


def grammar_archive(path, flattened, root=ROOT):
    files = [p for p in (root/'grammar').rglob('*') if p.is_file()]
    files.extend([root/'LICENSE', root/'NOTICE'])
    with tarfile.open(path, 'w:xz', preset=9 | lzma.PRESET_EXTREME) as tar:
        for source in sorted(files):
            with source.open('rb') as data:
                info = tarfile.TarInfo(source.relative_to(root).as_posix())
                info.size, info.mode = source.stat().st_size, 0o644
                tar.addfile(info, data)
        info = tarfile.TarInfo('grammar.ebnf')
        info.size, info.mode = len(flattened), 0o644
        tar.addfile(info, io.BytesIO(flattened))


def environment():
    env = dict(os.environ)
    # Release meaning must use exactly the checkout's locked, embedded rules.
    for key in ('ORACLE_GRAMMAR_DIR', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS'):
        if env.get(key):
            raise ValueError(f'release must not override {key}')
    return env


def build_features(root):
    manifest = tomllib.loads((root/'Cargo.toml').read_text())
    if any(target['name'] == 'compile-grammar' for target in manifest.get('bin', ())):
        return CODE_FEATURES
    return FACE_FEATURES


def build(root=ROOT):
    env = environment()
    features = build_features(root)
    binaries = ['native-export', 'grammar-export', 'family-check']
    if 'compiled-grammar' in features:
        binaries.append('compile-grammar')
    command = ['cargo', 'build', '--locked', '--release', '--features', ','.join(features)]
    for name in binaries:
        command += ['--bin', name]
    subprocess.run(command, cwd=root, env=env, check=True)
    info = json.loads(run('cargo', 'metadata', '--locked', '--no-deps', '--format-version=1', cwd=root))
    return Path(info['target_directory'])/'release'


def runtime_archive(binaries, path, staging, env):
    raw = staging/'grammar.table'
    subprocess.run([str(binaries/'compile-grammar'), str(raw)],
                   cwd=ROOT, env=env, check=True)
    filters = [{'id': lzma.FILTER_LZMA2, 'preset': 9 | lzma.PRESET_EXTREME,
                'dict_size': 32 * 1024 * 1024, 'lc': 4, 'pb': 0}]
    with raw.open('rb') as source, lzma.open(path, 'xb', filters=filters) as packed:
        shutil.copyfileobj(source, packed)


def native_smoke(binaries, runtime=None):
    fixture = [{'oracle_id': 'synthetic-draw', 'name': 'Synthetic draw', 'layout': 'normal',
                'type_line': 'Instant', 'mana_cost': '{U}', 'oracle_text': 'Draw a card.'},
               {'oracle_id': 'synthetic-refusal', 'name': 'Synthetic refusal', 'layout': 'normal',
                'type_line': 'Instant', 'oracle_text': 'Nonsense not in Oracle.'}]
    with tempfile.TemporaryDirectory() as directory:
        source, result = Path(directory)/'source.json', Path(directory)/'outcomes.jsonl'
        source.write_bytes(json_bytes(fixture))
        subprocess.run([str(binaries/'native-export'), str(source), str(result)],
                       cwd=directory, env=environment(), check=True)
        original = result.read_bytes()
        rows = [json.loads(line) for line in original.splitlines()]
        if runtime is not None:
            table, compiled = Path(directory)/'grammar.table', Path(directory)/'compiled.jsonl'
            with lzma.open(runtime, 'rb') as packed, table.open('xb') as decoded:
                shutil.copyfileobj(packed, decoded)
            subprocess.run([str(binaries/'native-export'), str(source), str(compiled),
                            '--compiled-table', str(table)], cwd=directory, env=environment(), check=True)
            if compiled.read_bytes() != original:
                raise ValueError('packaged compiled table changes native CLI outcomes')
    if [r['status'] for r in rows] != ['unique', 'refused']:
        raise ValueError('packaged native CLI recognition/refusal smoke test failed')


def crate_sources(path):
    # Cargo regenerates provenance and library lockfiles at each workspace
    # commit. Compare actual source/dependency declarations, then reuse the
    # original registry archive rather than relabel an existing version.
    generated = {'.cargo_vcs_info.json', 'Cargo.lock'}
    files = {}
    with tarfile.open(path) as archive:
        for member in archive.getmembers():
            if not member.isfile():
                continue
            name = member.name.split('/', 1)[-1]
            if name not in generated:
                data = archive.extractfile(member).read()
                files[name] = json_bytes(tomllib.loads(data.decode())) if name == 'Cargo.toml' else data
    if 'Cargo.toml.orig' not in files:
        raise ValueError('published package lacks original dependency declarations')
    return files


def compare_crate_sources(candidate, published):
    current, prior = crate_sources(candidate), crate_sources(published)
    changed = sorted(name for name in current.keys() | prior.keys() if current.get(name) != prior.get(name))
    if changed:
        raise ValueError('published model sources differ; bump its package version: '+', '.join(changed[:8]))


def package_archives(meta, reused):
    env = environment()
    target = Path(json.loads(run('cargo', 'metadata', '--locked', '--no-deps', '--format-version=1'))['target_directory'])/'package'
    versions = meta['model']['packages']
    published = {p: checksum for p in PACKAGES[:-1]
                 if (checksum := registry_checksum(p, versions[p])) is not None}
    archives = {}
    if published:
        subprocess.run(['cargo', 'package', '--locked', '--workspace', '--no-verify'], cwd=ROOT, env=env, check=True)
        for package, checksum in published.items():
            name = f'{package}-{versions[package]}.crate'
            path = reused/name
            fetch(f'https://crates.io/api/v1/crates/{package}/{versions[package]}/download', path, checksum)
            compare_crate_sources(target/name, path)
            archives[package] = path
    # Only unpublished prerequisites enter Cargo's temporary registry. Reused
    # versions resolve against their real registry checksums in dependent locks.
    selected = [p for p in PACKAGES if p not in published]
    command = ['cargo', 'package', '--locked']
    for package in selected:
        command += ['-p', package]
    subprocess.run(command, cwd=ROOT, env=env, check=True)
    archives.update({p: target/f'{p}-{versions[p]}.crate' for p in selected})
    return archives


def check_crate_sizes(paths):
    """The registry's default compressed upload limit applies to each crate."""
    for path in paths:
        size = path.stat().st_size
        if size > MAX_CRATE_BYTES:
            raise ValueError(f'{path.name}: {size} bytes exceeds the {MAX_CRATE_BYTES}-byte '
                             'crate limit; exclude repository-only data before publication')


def code_metadata(tag):
    meta = metadata()
    if tag != 'grammar-v'+meta['grammar']['version']:
        raise ValueError('code tag must match grammar package version')
    return meta


def check_families(binaries, *, reuse_results=None, reuse_grammar=None, record_results=None,
                   record_traces=False, verified_same_evaluator=False):
    families = json.loads((ROOT/'tests/families.json').read_text())
    family_check = [str(binaries/'family-check'), *families, '--compositional']
    if reuse_results is not None:
        family_check.append(f'--reuse-results={Path(reuse_results).resolve()}')
    if reuse_grammar is not None:
        family_check.append(f'--reuse-grammar={Path(reuse_grammar).resolve()}')
    if verified_same_evaluator:
        family_check.append('--verified-same-evaluator')
    if record_results is not None:
        family_check.append(f'--record-results={Path(record_results).resolve()}')
    if record_traces:
        family_check.append('--record-traces')
    subprocess.run(family_check, cwd=ROOT, env=environment(), check=True)


def code_bundle(out, tag, meta, binaries, archives, staging):
    env = environment()
    check_crate_sizes(archives.values())
    packed = staging/RUNTIME_ASSET
    runtime_archive(binaries, packed, staging, env)
    native_smoke(binaries, packed)
    out = fresh(out)
    shutil.copyfile(packed, out/RUNTIME_ASSET)
    for source in archives.values():
        shutil.copyfile(source, out/source.name)
    flattened = subprocess.check_output([str(binaries/'grammar-export')], cwd=out, env=env)
    grammar_archive(out/'grammar-sources.tar.xz', flattened)
    unchanged(meta)
    finish(out, {'format_version': 1, 'kind': 'oracle-grammar-code', 'tag': tag, **meta,
                 'build': {'locked': True, 'features': CODE_FEATURES}})


def code(out, tag, **family_options):
    meta = code_metadata(tag)
    environment()
    with tempfile.TemporaryDirectory() as directory:
        staging = Path(directory)
        archives = package_archives(meta, staging)
        binaries = build()
        check_families(binaries, **family_options)
        code_bundle(out, tag, meta, binaries, archives, staging)


def prepare(out, faces_out, tag, *, print_quality=False, prior_print_bundle=None,
            source_cache=None, **family_options):
    from face_releases import export_bundle, specification
    meta = code_metadata(tag)
    spec = specification(grammar_tag=tag, meta=meta)
    binaries = build()
    with tempfile.TemporaryDirectory() as directory, ThreadPoolExecutor(max_workers=1) as pool:
        staging = Path(directory)
        archives = pool.submit(package_archives, meta, staging)
        export_kwargs = {'print_quality': print_quality, 'prior_print_bundle': prior_print_bundle}
        if source_cache is not None:
            export_kwargs['source_cache'] = source_cache
        export_bundle(faces_out, spec, meta, binaries, **export_kwargs)
        check_families(binaries, **family_options)
        code_bundle(out, tag, meta, binaries, archives.result(), staging)


def population_id_field(scope):
    if not isinstance(scope, dict) or not isinstance(scope.get('policy'), str) or not scope['policy'].strip():
        raise ValueError('explicit population policy required')
    if not isinstance(scope.get('require_unique', False), bool):
        raise ValueError('require_unique must be a boolean')
    if not isinstance(scope.get('omit_initiative_reminder', False), bool):
        raise ValueError('omit_initiative_reminder must be a boolean')
    kind = scope.get('kind')
    if kind == 'all':
        return None
    if kind not in ('oracle_ids', 'exclude_oracle_ids'):
        raise ValueError('population must explicitly select all, oracle_ids or exclude_oracle_ids')
    field = 'oracle_ids' if kind == 'oracle_ids' else 'excluded_oracle_ids'
    ids = scope.get(field)
    if not isinstance(ids, list) or not ids or any(not isinstance(i, str) or not i for i in ids) or len(ids) != len(set(ids)):
        raise ValueError(f'{field} must be nonempty, distinct strings')
    return field


def source_spec(path, source):
    spec = json.loads(Path(path).read_text())
    if spec.get('format_version') != 1 or spec.get('provider') != 'scryfall':
        raise ValueError('expected source manifest format 1, provider scryfall')
    slug(spec.get('snapshot_id'))
    if digest(source) != sha(spec.get('sha256')):
        raise ValueError('Oracle source checksum mismatch')
    population_id_field(spec.get('population', {}))
    return spec


def gzip_rows(path, rows):
    with path.open('wb') as file:
        with gzip.GzipFile(filename='', mode='wb', fileobj=file, mtime=0) as zipped:
            for row in rows:
                zipped.write(json_bytes(row))


def face_source_identity(spec):
    return {
        'source_oracle': {k: spec[k] for k in ('provider', 'snapshot_id', 'sha256', 'url', 'encoding') if k in spec},
        'population': {**spec['population'], 'sha256': hashlib.sha256(json_bytes(spec['population'])).hexdigest()},
    }


def bundle(out, rows, meta, spec, revision, exporter_commit=None, source=None, *,
           features=FACE_FEATURES, print_rows=None, prior_print_bundle=None):
    if revision < 1:
        raise ValueError('export revision must be positive')
    identities = [json_bytes(row['identity']) for row in rows]
    if len(identities) != len(set(identities)):
        raise ValueError('duplicate source occurrence identity')
    if print_rows is not None:
        from print_quality import bundle_comparison, validate as validate_print
        print_counts = validate_print(print_rows, rows, record_reading_ids=True)
        print_comparison = bundle_comparison(prior_print_bundle, print_rows) if prior_print_bundle else None
    elif prior_print_bundle:
        raise ValueError('a prior print comparison requires current print measurements')
    counts = {key: 0 for key in ('unique', 'ambiguous', 'refused', 'limit')}
    for row in rows:
        version = row['format_version']
        if row['schema_version'] != meta['model']['schema_version'] or version not in (1, 2):
            raise ValueError('outcome schema/container mismatch')
        status = row['status']
        if status not in counts:
            raise ValueError('unknown outcome status')
        readings = row['readings']
        if version == 2 and (
            row.get('record_kind') != 'sticker_sheet' or
            any(r['card'].get('layout') != 'StickerSheet'
                or r['card'].get('schema_version') != row['schema_version']
                or r['card'].get('faces') != []
                for r in readings)
        ):
            raise ValueError('invalid sticker sheet outcome')
        cards = {json_bytes(r['card']) for r in readings}
        expected = 'unique' if len(cards) == 1 else 'ambiguous' if len(cards) > 1 else None
        if status in ('unique', 'ambiguous') and (expected != status or row['semantic_readings'] != len(cards)):
            raise ValueError('success status disagrees with distinct reading count')
        if status in ('refused', 'limit') and readings:
            raise ValueError('refusal cannot contain partial success')
        counts[status] += 1
    if spec['population'].get('require_unique', False) and counts['unique'] != len(rows):
        failures = ', '.join(f'{count} {status}' for status, count in counts.items()
                             if status != 'unique' and count)
        raise ValueError(f'population requires a unique parse for every face ({failures})')
    rows = sorted(rows, key=lambda row: (row['identity']['record_index'], row['identity']['face_index']))
    out = fresh(out)
    if source is not None:
        filename = 'oracle-source.jsonl.gz' if spec.get('encoding') == 'jsonl-gzip' else 'oracle-source.json'
        if digest(source) != spec['sha256']:
            raise ValueError('Oracle source checksum mismatch')
        shutil.copyfile(source, out/filename)
    gzip_rows(out/'outcomes.jsonl.gz', rows)
    gzip_rows(out/'faces.jsonl.gz', (r for r in rows if r['status'] == 'unique'))
    coverage = {'input_faces': len(rows), 'counts': counts,
                'gates': {'whole_input_native_parse': True, 'typed_validation': True,
                          'reference_agreement': 'not_run', 'print_reparse': 'not_run', 'exact_wording': 'not_run'}}
    if print_rows is not None:
        coverage['print_quality'] = print_counts
        coverage['gates']['print_reparse'] = 'measured_default_profile'
        coverage['gates']['exact_wording'] = 'measured_default_profile'
        print_rows = sorted(print_rows, key=lambda r: (r['identity']['record_index'], r['identity']['face_index']))
        gzip_rows(out/'print-quality.jsonl.gz', print_rows)
        if print_comparison is not None:
            (out/'print-changes.json').write_bytes(json_bytes(print_comparison))
            coverage['print_comparison'] = {k: v for k, v in print_comparison.items()
                                            if k not in ('changes', 'availability_changes')}
    (out/'coverage.json').write_bytes(json_bytes(coverage))
    tag = f"faces-oracle-{spec['snapshot_id']}-s{meta['model']['schema_version']}-g{meta['grammar']['version']}-r{revision}"
    finish(out, {'format_version': 1, 'kind': 'oracle-grammar-native-faces', 'tag': tag, **meta,
                 **face_source_identity(spec),
                 'exporter': {'commit': exporter_commit or meta['grammar']['commit'], 'revision': revision},
                 'options': {'source_format': 'scryfall-oracle-json', 'features': features,
                             'parser_limits': 'crate defaults', 'all_readings': True}, 'counts': coverage})


def faces(source, spec_path, out, revision, *, print_quality=False, prior_print_bundle=None):
    meta = metadata()
    producer = json.loads(json.dumps(meta))
    # Data releases can only use a reviewed, immutable code-release commit.
    tag = 'grammar-v'+meta['grammar']['version']
    grammar_commit = run('git', 'rev-parse', tag+'^{commit}')
    exporter_commit = meta['grammar']['commit']
    compiled_inputs = ('Cargo.toml', 'Cargo.lock', 'src', 'crates', 'grammar',
                       'pins/model.json', 'rust-toolchain.toml', '.cargo/config.toml')
    changed = subprocess.run(['git', 'diff', '--quiet', grammar_commit, exporter_commit,
                              '--', *compiled_inputs], cwd=ROOT)
    if changed.returncode:
        raise ValueError('compiled grammar differs from code release; release a new crate version')
    meta['grammar']['commit'] = grammar_commit
    spec = source_spec(spec_path, source)
    from face_releases import records as source_records
    records = source_records(source, spec)
    expected = sum(len(record.get('card_faces', [record])) for record in records)
    binaries = build()
    with tempfile.TemporaryDirectory() as directory:
        selected, output = Path(directory)/'selected.json', Path(directory)/'outcomes.jsonl'
        selected.write_bytes(json_bytes(records))
        subprocess.run([str(binaries/'native-export'), str(selected), str(output)], cwd=directory,
                       env=environment(), check=True)
        rows = [json.loads(line) for line in output.read_text().splitlines()]
        print_rows = measure_print_quality(print_quality or prior_print_bundle, binaries, output, Path(directory),
                                           rows=rows, grammar=meta['grammar'], prior_dir=prior_print_bundle)

    if len(rows) != expected:
        raise ValueError('missing input face outcomes')
    unchanged(producer)
    bundle(out, rows, meta, spec, revision, exporter_commit, source, features=build_features(ROOT),
           print_rows=print_rows, prior_print_bundle=prior_print_bundle)


def measure_print_quality(enabled, binaries, outcomes, directory, *, rows, grammar, prior_dir):
    if not enabled:
        return None
    from print_quality import measure
    return measure(binaries/'native-export', outcomes, directory/'print-quality.jsonl',
                   cwd=directory, env=environment(), rows=rows, grammar=grammar, prior_dir=prior_dir)


def registry_checksum(package, version):
    if not re.fullmatch(r'[a-z0-9-]+', package) or not re.fullmatch(r'\d+\.\d+\.\d+', version):
        raise ValueError('invalid crate identity')
    request = urllib.request.Request(f'https://crates.io/api/v1/crates/{package}/{version}',
                                     headers={'User-Agent': 'oracle-grammar-release/1'})
    try:
        with urllib.request.urlopen(request) as response:
            return json.load(response)['version']['checksum']
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def publish_crates(out, root=ROOT):
    manifest = verify(out)
    if manifest['kind'] != 'oracle-grammar-code' or metadata(root)['grammar'] != manifest['grammar']:
        raise ValueError('publish must use the exact clean code release checkout')
    for package in PACKAGES:
        version = manifest['model']['packages'][package]
        asset = f'{package}-{version}.crate'
        expected = manifest['assets'][asset]['sha256']
        published = registry_checksum(package, version)
        if published:
            if published != expected:
                raise ValueError(f'existing {package} {version} differs; use a new version')
            continue
        subprocess.run(['cargo', 'publish', '--locked', '--dry-run', '-p', package], cwd=root, check=True)
        target = Path(json.loads(run('cargo', 'metadata', '--locked', '--no-deps',
                                     '--format-version=1', cwd=root))['target_directory'])
        # Cargo 1.98 publish stages its candidate separately from cargo package.
        # A previous package archive at the parent path is not dry-run evidence.
        if digest(target/'package'/'tmp-crate'/asset) != expected:
            raise ValueError(f'dry-run package differs from reviewed release: {asset}')
        subprocess.run(['cargo', 'publish', '--locked', '-p', package], cwd=root, check=True)
        # cargo publish waits for index availability. A retry verifies exact bytes.
        if registry_checksum(package, version) != expected:
            raise ValueError(f'published registry checksum differs: {asset}')


def github_release(tag, repository):
    slug(tag)
    if not re.fullmatch(r'[\w.-]+/[\w.-]+', repository):
        raise ValueError('invalid GitHub repository')
    probe = subprocess.run(['gh', 'release', 'view', tag, '--repo', repository,
                            '--json', 'tagName,isDraft,isPrerelease'], capture_output=True, text=True)
    if probe.stderr.strip() == 'release not found' and probe.returncode == 1:
        return None
    if probe.returncode:
        raise ValueError(probe.stderr.strip() or f'could not look up GitHub release {tag}')
    release = json.loads(probe.stdout)
    if release['tagName'] != tag:
        raise ValueError(f'GitHub returned a different release for {tag}')
    return release


def is_final_release(release):
    return release is not None and not (release['isDraft'] or release['isPrerelease'])


def github_release_manifest(tag, repository):
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(['gh', 'release', 'download', tag, '--repo', repository,
                        '--dir', directory], check=True)
        return verify(directory)


def check_github_tag(tag, repository, commit):
    # Resolve the actual tag, including annotated tags, rather than target_commitish.
    endpoint = f'repos/{repository}/commits/refs%2Ftags%2F{tag}'
    if run('gh', 'api', endpoint, '--jq', '.sha') != commit:
        raise ValueError(f'GitHub tag {tag} points to a different commit')


def publication_complete(tag, repository, root):
    from face_releases import specification, tag_for

    meta = producer_identity(root)
    if tag != 'grammar-v'+meta['grammar']['version']:
        raise ValueError('code tag must match grammar package version')
    spec = specification(grammar_tag=tag, root=root, meta=meta)
    face_tag = tag_for(spec, meta)
    if not all(is_final_release(github_release(t, repository)) for t in (tag, face_tag)):
        return False
    commit = meta['grammar']['commit']
    code, faces = (github_release_manifest(t, repository) for t in (tag, face_tag))
    face_identity = {**face_source_identity(spec['source']),
                     'exporter': {'commit': commit, 'revision': spec['revision']}}
    for manifest, wanted_tag, expected in (
        (code, tag, {'kind': 'oracle-grammar-code'}),
        (faces, face_tag, {'kind': 'oracle-grammar-native-faces', **face_identity}),
    ):
        if any(manifest.get(k) != v for k, v in {**meta, 'tag': wanted_tag, **expected}.items()):
            raise ValueError(f'published bundle {wanted_tag} differs from the tagged release inputs')
        check_github_tag(wanted_tag, repository, commit)
    source = spec['source']
    source_asset = 'oracle-source.jsonl.gz' if source.get('encoding') == 'jsonl-gzip' else 'oracle-source.json'
    if faces['assets'][source_asset]['sha256'] != source['sha256']:
        raise ValueError(f'published Oracle source checksum differs: {face_tag}')
    for package, version in meta['model']['packages'].items():
        if registry_checksum(package, version) != code['assets'][f'{package}-{version}.crate']['sha256']:
            raise ValueError(f'published registry checksum differs: {package} {version}')
    return True


def github_notes(manifest):
    commit = manifest['grammar']['commit']
    notes = f"{manifest['kind']} from {commit}. See manifest.json for versions, source scope and checksums."
    comparison = manifest.get('counts', {}).get('print_comparison')
    if comparison:
        notes += (f"\n\nDefault printed wording changed on {comparison['changed_faces']} of "
                  f"{comparison['comparable_faces']} comparable faces with unchanged Oracle text "
                  f"since {comparison['prior_tag']}.")
        newly_verified = comparison.get('newly_verified_faces', 0)
        no_longer_verified = comparison.get('no_longer_verified_faces', 0)
        if newly_verified or no_longer_verified:
            notes += (f" Verified print became available for {newly_verified} faces and became "
                      f"unavailable for {no_longer_verified} faces.")
        notes += " See print-changes.json for affected faces."
    return notes


def github(out, repository, draft=True):
    manifest = verify(out)
    tag, commit = manifest['tag'], manifest['grammar']['commit']
    target = manifest.get('exporter', {}).get('commit', commit)
    existing = github_release(tag, repository)
    if existing:
        if not is_final_release(existing):
            raise ValueError(f'{tag} is not a final release; inspect it before retrying')
        check_github_tag(tag, repository, target)
        if github_release_manifest(tag, repository) != manifest:
            raise ValueError(f'published bundle {tag} differs from the prepared release')
        print(f'{tag} is already published and verified')
        return
    notes = github_notes(manifest)
    subprocess.run(['gh', 'release', 'create', tag, '--repo', repository, '--target', target,
                    '--draft', '--title', tag, '--notes', notes,
                    *map(str, sorted(Path(out).iterdir()))], check=True)
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(['gh', 'release', 'download', tag, '--repo', repository, '--dir', directory], check=True)
        verify(directory)
        if digest(Path(directory)/'manifest.json') != digest(Path(out)/'manifest.json'):
            raise ValueError('uploaded manifest differs')
    if not draft:
        subprocess.run(['gh', 'release', 'edit', tag, '--repo', repository, '--draft=false'], check=True)


def fetch(url, path, checksum):
    if not url.startswith('https://'):
        raise ValueError('release inputs require HTTPS')
    sha(checksum)
    request = urllib.request.Request(url, headers={'User-Agent': 'oracle-grammar-release/1'})
    with urllib.request.urlopen(request) as response, Path(path).open('xb') as file:
        shutil.copyfileobj(response, file)
    if digest(path) != checksum:
        Path(path).unlink()
        raise ValueError('download checksum mismatch')


def face_spec(tag, root=ROOT):
    from face_releases import specification
    return specification(tag=tag, root=root)


def faces_tag(tag, out, **print_options):
    from face_releases import export
    export(out, tag=tag, **print_options)


def print_options(parser):
    parser.add_argument('--print-quality', action='store_true', help='measure default verified print wording per face')
    parser.add_argument('--prior-print-bundle', help='verified prior faces bundle with print-quality evidence')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest='command', required=True)
    for command in ('code', 'prepare'):
        p = subs.add_parser(command); p.add_argument('--out', required=True); p.add_argument('--tag', required=True)
        p.add_argument('--reuse-family-results', help='trusted local family receipt for matching inputs')
        p.add_argument('--reuse-family-grammar', help='grammar directory matching the prior traced receipt')
        p.add_argument('--verified-same-evaluator', action='store_true',
                       help='allow cross-grammar reuse after verifying evaluator, schema and toolchain match')
        p.add_argument('--record-family-results', help='write a receipt for subsequent checks')
        p.add_argument('--record-family-traces', action='store_true',
                       help='include print/parse traces in the recorded family receipt')
        if command == 'prepare':
            p.add_argument('--faces-out', required=True)
            p.add_argument('--source-cache', help='SHA-256-verified local file or cache directory for Oracle source')
            print_options(p)
    p = subs.add_parser('fast')
    p.add_argument('--tag', required=True)
    p.add_argument('--out-root', help='directory where code/ and faces/ bundles are written')
    p.add_argument('--producer', help='persistent clean producer clone path')
    p.add_argument('--evidence-dir', help='directory storing verified per-release family evidence')
    p.add_argument('--reuse-evidence', help='explicit prior release evidence directory to reuse')
    p.add_argument('--source-cache', help='SHA-256-verified local Oracle source file or cache directory')
    p.add_argument('--jobs', type=int, help='Cargo build parallelism (CARGO_BUILD_JOBS)')
    p.add_argument('--threads', type=int, help='export and family-check thread budget (ORACLE_GRAMMAR_THREADS)')
    p.add_argument('--repo', help='GitHub OWNER/REPO for --publish')
    p.add_argument('--publish', action='store_true', help='publish crates and both GitHub releases after verify')
    print_options(p)
    p = subs.add_parser('face-tag-route'); p.add_argument('--tag', required=True)
    p = subs.add_parser('faces-code'); p.add_argument('--tag', required=True); p.add_argument('--out', required=True)
    p.add_argument('--source-cache', help='SHA-256-verified local file or cache directory for Oracle source')
    print_options(p)
    p = subs.add_parser('faces-tag'); p.add_argument('--tag', required=True); p.add_argument('--out', required=True)
    p.add_argument('--source-cache', help='SHA-256-verified local file or cache directory for Oracle source')
    print_options(p)
    p = subs.add_parser('faces'); p.add_argument('--source', required=True); p.add_argument('--source-manifest', required=True)
    p.add_argument('--out', required=True); p.add_argument('--revision', type=int, default=1)
    print_options(p)
    p = subs.add_parser('fetch'); p.add_argument('--url', required=True); p.add_argument('--out', required=True); p.add_argument('--sha256', required=True)
    p = subs.add_parser('verify'); p.add_argument('directory')
    p = subs.add_parser('publish-crates'); p.add_argument('directory')
    p.add_argument('--root', type=Path, default=ROOT,
                   help='exact clean producer checkout for the prepared release')
    p = subs.add_parser('github'); p.add_argument('directory'); p.add_argument('--repo', required=True)
    p.add_argument('--publish', action='store_true', help='publish after verifying uploaded draft assets')
    p = subs.add_parser('publication-status')
    p.add_argument('--tag', required=True); p.add_argument('--repo', required=True)
    p.add_argument('--root', type=Path, required=True, help='exact tagged producer checkout')
    args = parser.parse_args()
    quality = {k: getattr(args, k) for k in ('print_quality', 'prior_print_bundle') if hasattr(args, k)}
    if getattr(args, 'source_cache', None) is not None and args.command in ('faces-code', 'faces-tag'):
        quality['source_cache'] = args.source_cache
    family_options = {}
    if args.command in ('code', 'prepare'):
        family_options = {
            'reuse_results': args.reuse_family_results,
            'reuse_grammar': args.reuse_family_grammar,
            'record_results': args.record_family_results,
            'record_traces': args.record_family_traces,
            'verified_same_evaluator': args.verified_same_evaluator,
        }
    if args.command == 'code':
        code(args.out, args.tag, **family_options)
    elif args.command == 'prepare':
        prepare(args.out, args.faces_out, args.tag, source_cache=args.source_cache,
                **family_options, **quality)
    elif args.command == 'fast':
        from release_fast import fast_release
        fast_release(
            args.tag, out_root=args.out_root, producer_dir=args.producer,
            evidence_root=args.evidence_dir, reuse_evidence=args.reuse_evidence,
            source_cache=args.source_cache, jobs=args.jobs, threads=args.threads,
            repo=args.repo, publish=args.publish, **quality,
        )
    elif args.command == 'face-tag-route':
        from face_releases import pushed_tag_route
        print(pushed_tag_route(args.tag))
    elif args.command == 'faces-code':
        from face_releases import export
        export(args.out, grammar_tag=args.tag, **quality)
    elif args.command == 'faces-tag': faces_tag(args.tag, args.out, **quality)
    elif args.command == 'faces': faces(args.source, args.source_manifest, args.out, args.revision, **quality)
    elif args.command == 'fetch': fetch(args.url, args.out, args.sha256)
    elif args.command == 'verify': verify(args.directory)
    elif args.command == 'publish-crates': publish_crates(args.directory, args.root.resolve())
    elif args.command == 'github': github(args.directory, args.repo, not args.publish)
    elif args.command == 'publication-status':
        print('published' if publication_complete(args.tag, args.repo, args.root.resolve()) else 'pending')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
