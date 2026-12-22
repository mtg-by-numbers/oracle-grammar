"""Verified incremental release evidence and persistent clean-producer fast releases."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

import releases

EVIDENCE_FORMAT = 1


def _normalized_cargo_toml(path):
    data = tomllib.loads(path.read_text())
    if 'package' in data and 'version' in data['package']:
        data['package'] = {**data['package'], 'version': '<version>'}
    return releases.json_bytes(data)


def _normalized_cargo_lock(path):
    data = tomllib.loads(path.read_text())
    packages = []
    for pkg in data.get('package', ()):
        if pkg.get('name') == 'oracle-ir-grammar':
            pkg = {**pkg, 'version': '<version>'}
        packages.append(pkg)
    data['package'] = packages
    return releases.json_bytes(data)


def evaluator_identity(root=releases.ROOT):
    """Digest of all compiled evaluator inputs, ignoring syntax files and grammar crate version."""
    root = Path(root)
    digest = hashlib.sha256()
    paths = sorted((root/'src').rglob('*.rs'))
    paths += sorted(
        p for p in (root/'crates').rglob('*')
        if p.is_file() and p.suffix in ('.rs', '.toml', '.json', '.json5', '.txt')
        and not {'target', '.cache'}.intersection(p.relative_to(root/'crates').parts)
    )
    for path in paths:
        rel = path.relative_to(root).as_posix().encode()
        digest.update(rel + b'\0' + path.read_bytes() + b'\0')
    digest.update(b'Cargo.toml\0' + _normalized_cargo_toml(root/'Cargo.toml') + b'\0')
    digest.update(b'Cargo.lock\0' + _normalized_cargo_lock(root/'Cargo.lock') + b'\0')
    for name in ('pins/model.json', '.cargo/config.toml', 'rust-toolchain.toml',
                 'grammar/lexical.ebnf', 'grammar/print-model.txt', 'grammar/print-weights.txt'):
        path = root/name
        digest.update(name.encode() + b'\0' + path.read_bytes() + b'\0')
    model = releases.model_identity(root)
    return {
        'schema_version': model['schema_version'],
        'evaluator_sha256': digest.hexdigest(),
        'toolchain': {
            'rustc': releases.run('rustc', '-V', cwd=root),
            'cargo': releases.run('cargo', '-V', cwd=root),
        },
    }


def grammar_inputs_sha256(grammar_dir):
    grammar_dir = Path(grammar_dir)
    if not grammar_dir.is_dir():
        raise ValueError(f'missing grammar snapshot: {grammar_dir}')
    inputs = {
        'grammar/' + p.relative_to(grammar_dir).as_posix(): releases.digest(p)
        for p in sorted(grammar_dir.rglob('*')) if p.is_file()
    }
    if not inputs:
        raise ValueError(f'empty grammar snapshot: {grammar_dir}')
    return hashlib.sha256(releases.json_bytes(inputs)).hexdigest()


def verify_evidence(directory):
    directory = Path(directory).resolve()
    manifest = json.loads((directory/'evidence.json').read_text())
    if manifest.get('format_version') != EVIDENCE_FORMAT:
        raise ValueError(f'unrecognized evidence format in {directory}')
    receipt = directory/'family-passes.jsonl'
    grammar_dir = directory/'grammar'
    if not receipt.is_file() or releases.digest(receipt) != releases.sha(manifest.get('family_receipt_sha256')):
        raise ValueError(f'family receipt checksum mismatch in {directory}')
    if grammar_inputs_sha256(grammar_dir) != releases.sha(manifest.get('grammar_inputs_sha256')):
        raise ValueError(f'grammar snapshot checksum mismatch in {directory}')
    return manifest, receipt, grammar_dir


def record_evidence(destination, meta, evaluator, receipt_path, grammar_dir):
    destination = Path(destination).resolve()
    destination.parent.mkdir(parents=True, exist_ok=True)
    receipt_path = Path(receipt_path).resolve()
    grammar_dir = Path(grammar_dir).resolve()
    if not receipt_path.is_file():
        raise ValueError(f'missing family receipt to record: {receipt_path}')
    staged = Path(tempfile.mkdtemp(prefix='.evidence-', dir=destination.parent))
    try:
        shutil.copy2(receipt_path, staged/'family-passes.jsonl')
        shutil.copytree(grammar_dir, staged/'grammar')
        manifest = {
            'format_version': EVIDENCE_FORMAT,
            'tag': 'grammar-v' + meta['grammar']['version'],
            'commit': meta['grammar']['commit'],
            'grammar_inputs_sha256': meta['grammar']['inputs_sha256'],
            'family_receipt_sha256': releases.digest(staged/'family-passes.jsonl'),
            'evaluator': evaluator,
        }
        (staged/'evidence.json').write_bytes(releases.json_bytes(manifest))
        verify_evidence(staged)
        backup = None
        if destination.exists():
            backup = Path(tempfile.mkdtemp(prefix='.evidence-old-', dir=destination.parent))
            backup.rmdir()
            destination.rename(backup)
        try:
            staged.rename(destination)
        except BaseException:
            if backup is not None and backup.exists() and not destination.exists():
                backup.rename(destination)
            raise
        if backup is not None and backup.exists():
            shutil.rmtree(backup)
    finally:
        if staged.exists():
            shutil.rmtree(staged)
    return destination


def select_evidence(current_evaluator, *, explicit=None, evidence_root=None):
    """Return verified (manifest, receipt, grammar_dir) matching current_evaluator, or None."""
    if explicit is not None:
        manifest, receipt, grammar_dir = verify_evidence(explicit)
        if manifest.get('evaluator') != current_evaluator:
            print(f"reuse skipped: evaluator, schema or toolchain changed since {manifest.get('tag')}",
                  file=sys.stderr)
            return None
        return manifest, receipt, grammar_dir
    if evidence_root is None:
        return None
    root = Path(evidence_root)
    if not root.is_dir():
        return None
    candidates = sorted(
        (p for p in root.iterdir() if p.is_dir() and not p.name.startswith('.')),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    for candidate in candidates:
        try:
            manifest, receipt, grammar_dir = verify_evidence(candidate)
        except (OSError, ValueError, json.JSONDecodeError):
            continue
        if manifest.get('evaluator') == current_evaluator:
            return manifest, receipt, grammar_dir
    return None


def sync_producer(main_root, producer_dir, commit):
    """Prepare or refresh a persistent clean producer checkout at `commit`."""
    main_root = Path(main_root).resolve()
    producer_dir = Path(producer_dir).resolve()
    if (producer_dir/'.git').exists():
        subprocess.run(['git', 'fetch', '--no-tags', str(main_root), commit],
                       cwd=producer_dir, check=True)
        subprocess.run(['git', 'checkout', '--detach', '--force', commit],
                       cwd=producer_dir, check=True)
        subprocess.run(['git', 'clean', '-fdx'], cwd=producer_dir, check=True)
    else:
        if producer_dir.exists():
            raise ValueError(f'producer path exists without .git: {producer_dir}')
        producer_dir.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(['git', 'clone', '--no-local', '--no-checkout',
                        str(main_root), str(producer_dir)], check=True)
        subprocess.run(['git', 'checkout', '--detach', commit], cwd=producer_dir, check=True)
    actual = releases.run('git', 'rev-parse', 'HEAD', cwd=producer_dir)
    if actual != commit:
        raise ValueError(f'producer checkout is at {actual}, expected {commit}')
    if releases.run('git', 'status', '--porcelain', cwd=producer_dir):
        raise ValueError('producer checkout is not clean')
    return producer_dir


def resolve_release_commit(main_root, tag):
    """Resolve tag if present, else HEAD after confirming tracked files are clean."""
    probe = subprocess.run(['git', 'rev-parse', '--verify', f'refs/tags/{tag}^{{commit}}'],
                           cwd=main_root, capture_output=True, text=True)
    if probe.returncode == 0:
        return probe.stdout.strip()
    dirty = (subprocess.run(['git', 'diff', '--quiet'], cwd=main_root).returncode != 0
             or subprocess.run(['git', 'diff', '--cached', '--quiet'], cwd=main_root).returncode != 0)
    if dirty:
        raise ValueError('uncommitted tracked changes present; commit before running fast release')
    return releases.run('git', 'rev-parse', 'HEAD', cwd=main_root)


def fast_release(
    tag,
    *,
    main_root=releases.ROOT,
    out_root=None,
    producer_dir=None,
    evidence_root=None,
    reuse_evidence=None,
    source_cache=None,
    jobs=None,
    threads=None,
    print_quality=False,
    prior_print_bundle=None,
    repo=None,
    publish=False,
):
    """Prepare (and optionally publish) a release reusing verified prior evidence and caches."""
    if publish and not repo:
        raise ValueError('--publish requires --repo OWNER/REPO')
    releases.environment()
    main_root = Path(main_root).resolve()
    commit = resolve_release_commit(main_root, tag)
    producer_dir = Path(producer_dir) if producer_dir else main_root/'.cache/release-producer'
    evidence_root = Path(evidence_root) if evidence_root else main_root/'.cache/release-evidence'
    source_cache = Path(source_cache) if source_cache else main_root/'.cache/oracle-source'
    out_root = Path(out_root) if out_root else main_root/'.cache'/f'release-{tag}'
    code_out = out_root/'code'
    faces_out = out_root/'faces'

    started = time.monotonic()
    producer = sync_producer(main_root, producer_dir, commit)
    meta = releases.metadata(producer)
    if tag != 'grammar-v' + meta['grammar']['version']:
        raise ValueError(f"tag {tag} does not match producer version {meta['grammar']['version']}")
    evaluator = evaluator_identity(producer)
    selected = select_evidence(evaluator, explicit=reuse_evidence, evidence_root=evidence_root)

    env = releases.environment()
    env.setdefault('CARGO_TARGET_DIR', str(main_root/'target'))
    env.setdefault('CARGO_INCREMENTAL', '1')
    if jobs is not None:
        env['CARGO_BUILD_JOBS'] = str(jobs)
    else:
        env.setdefault('CARGO_BUILD_JOBS', str(min(8, os.cpu_count() or 1)))
    if threads is not None:
        env['ORACLE_GRAMMAR_THREADS'] = str(threads)
    else:
        env.setdefault('ORACLE_GRAMMAR_THREADS', str(min(16, os.cpu_count() or 1)))

    with tempfile.TemporaryDirectory() as directory:
        new_receipt = Path(directory)/'family-passes.jsonl'
        cmd = [
            sys.executable, str(producer/'tools/releases.py'), 'prepare',
            '--tag', tag,
            '--out', str(code_out),
            '--faces-out', str(faces_out),
            '--source-cache', str(source_cache),
            '--record-family-results', str(new_receipt),
            '--record-family-traces',
        ]
        if selected is not None:
            prior_manifest, prior_receipt, prior_grammar = selected
            print(f"reusing verified family evidence from {prior_manifest['tag']} ({prior_manifest['commit'][:8]})",
                  file=sys.stderr)
            cmd += [
                '--reuse-family-results', str(prior_receipt),
                '--reuse-family-grammar', str(prior_grammar),
                '--verified-same-evaluator',
            ]
        else:
            print('no matching prior release evidence; running full family gate and recording new evidence',
                  file=sys.stderr)
        if print_quality:
            cmd.append('--print-quality')
        if prior_print_bundle:
            cmd += ['--prior-print-bundle', str(Path(prior_print_bundle).resolve())]
        subprocess.run(cmd, cwd=producer, env=env, check=True)
        releases.verify(code_out)
        releases.verify(faces_out)
        recorded = record_evidence(evidence_root/tag, meta, evaluator, new_receipt, producer/'grammar')

    prepare_seconds = time.monotonic() - started
    print(f'prepared {tag} in {prepare_seconds:.1f}s (evidence recorded at {recorded})', file=sys.stderr)

    if publish:
        pub_start = time.monotonic()
        subprocess.run([sys.executable, str(main_root/'tools/releases.py'),
                        'publish-crates', str(code_out), '--root', str(producer)],
                       cwd=main_root, env=env, check=True)
        subprocess.run([sys.executable, str(main_root/'tools/releases.py'),
                        'github', str(code_out), '--repo', repo, '--publish'],
                       cwd=main_root, env=env, check=True)
        subprocess.run([sys.executable, str(main_root/'tools/releases.py'),
                        'github', str(faces_out), '--repo', repo, '--publish'],
                       cwd=main_root, env=env, check=True)
        status = subprocess.check_output(
            [sys.executable, str(main_root/'tools/releases.py'), 'publication-status',
             '--tag', tag, '--repo', repo, '--root', str(producer)],
            cwd=main_root, env=env, text=True,
        ).strip()
        if status != 'published':
            raise ValueError(f'publication verification returned {status!r}')
        print(f'published {tag} in {time.monotonic() - pub_start:.1f}s (total {time.monotonic() - started:.1f}s)',
              file=sys.stderr)

    return {'code': code_out, 'faces': faces_out, 'evidence': recorded, 'producer': producer}
