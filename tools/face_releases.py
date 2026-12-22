"""Export pinned source with an exact code tag, independently of exporter changes."""
from contextlib import contextmanager
import gzip
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

import releases


def source_config(source):
    if source.get('format_version') != 1 or source.get('provider') != 'scryfall':
        raise ValueError('expected source manifest format 1, provider scryfall')
    releases.slug(source.get('snapshot_id'))
    releases.sha(source.get('sha256'))
    if not str(source.get('url', '')).startswith('https://'):
        raise ValueError('source URL must use HTTPS')
    if source.get('encoding', 'json') not in ('json', 'jsonl-gzip'):
        raise ValueError('unsupported Oracle source encoding')
    releases.population_id_field(source.get('population', {}))


def tag_for(spec, meta):
    source_config(spec.get('source', {}))
    revision = spec.get('revision')
    if spec.get('format_version') != 1 or not isinstance(revision, int) or isinstance(revision, bool) or revision < 1:
        raise ValueError('release specification requires format 1 and a positive integer revision')
    if spec.get('grammar_tag') != 'grammar-v'+meta['grammar']['version']:
        raise ValueError('grammar tag and package version disagree')
    return (f"faces-oracle-{spec['source']['snapshot_id']}-s{meta['model']['schema_version']}"
            f"-g{meta['grammar']['version']}-r{revision}")


@contextmanager
def producer(tag, root):
    if not re.fullmatch(r'grammar-v\d+\.\d+\.\d+', tag or ''):
        raise ValueError('expected an immutable grammar-v<VERSION> tag')
    commit = releases.run('git', 'rev-parse', 'refs/tags/'+tag+'^{commit}', cwd=root)
    with tempfile.TemporaryDirectory() as directory:
        checkout = Path(directory)/'producer'
        subprocess.run(['git', 'worktree', 'add', '--detach', str(checkout), commit], cwd=root, check=True)
        try:
            meta = releases.metadata(checkout)
            if tag != 'grammar-v'+meta['grammar']['version']:
                raise ValueError('grammar tag and package version disagree')
            yield checkout, meta
        finally:
            subprocess.run(['git', 'worktree', 'remove', '--force', str(checkout)], cwd=root, check=True)


def specification(tag=None, grammar_tag=None, root=releases.ROOT, meta=None):
    if bool(tag) == bool(grammar_tag):
        raise ValueError('specify exactly one face tag or grammar tag')
    if tag:
        releases.slug(tag)
        path = root/'releases'/'faces'/(tag+'.json')
    else:
        path = root/'releases'/'oracle-source.json'
    spec = json.loads(path.read_text())
    if grammar_tag:
        spec['grammar_tag'] = grammar_tag
    if meta is None:
        with producer(spec.get('grammar_tag'), root) as (_, meta):
            expected = tag_for(spec, meta)
    else:
        expected = tag_for(spec, meta)
    if tag and tag != expected:
        raise ValueError('face tag, grammar tag and release specification disagree')
    return spec


def pushed_tag_route(tag, root=releases.ROOT):
    releases.slug(tag)
    if (root/'releases'/'faces'/(tag+'.json')).is_file():
        return 'export'
    model = releases.model_identity(root)
    version = model['packages']['oracle-ir-grammar']
    meta = {'grammar': {'version': version}, 'model': model}
    grammar_tag = 'grammar-v'+version
    spec = specification(grammar_tag=grammar_tag, root=root, meta=meta)
    if tag != tag_for(spec, meta):
        raise ValueError(f'missing explicit face specification for {tag}')
    producer = releases.run('git', 'rev-parse', 'refs/tags/'+grammar_tag+'^{commit}', cwd=root)
    if producer != releases.run('git', 'rev-parse', 'HEAD', cwd=root):
        raise ValueError('companion face tag must point to its exact code tag')
    return 'companion'


def records(source, spec):
    if spec.get('encoding', 'json') not in ('json', 'jsonl-gzip'):
        raise ValueError('unsupported Oracle source encoding')
    if releases.digest(source) != spec['sha256']:
        raise ValueError('Oracle source checksum mismatch')
    if spec.get('encoding', 'json') == 'jsonl-gzip':
        with gzip.open(source, 'rt', encoding='utf-8') as stream:
            values = [json.loads(line) for line in stream if line.strip()]
    else:
        values = json.loads(Path(source).read_text())
    if not isinstance(values, list) or not values or any(not isinstance(r, dict) for r in values):
        raise ValueError('source must contain a nonempty Oracle record array')
    scope = spec['population']
    field = releases.population_id_field(scope)
    selected = values
    if field is not None:
        ids = set(scope[field])
        if not ids.issubset(r.get('oracle_id') for r in values):
            raise ValueError('population lists missing source records')
        inclusive = scope['kind'] == 'oracle_ids'
        selected = [r for r in values if (r.get('oracle_id') in ids) == inclusive]
        if not selected:
            raise ValueError('population excludes every source record')
    if scope.get('omit_initiative_reminder', False):
        return [standard_faces(record) for record in selected]
    return selected


def standard_faces(record):
    """Keep the Undercity face at its provider index; its reverse is a reminder aid."""
    if record.get('name') == 'Undercity // The Initiative':
        faces = record.get('card_faces', [])
        if (record.get('layout') != 'double_faced_token'
                or not isinstance(faces, list) or len(faces) != 2
                or not all(isinstance(face, dict) for face in faces)
                or faces[0].get('name') != 'Undercity'
                or faces[0].get('type_line') != 'Dungeon — Undercity'
                or faces[1].get('name') != 'The Initiative'
                or faces[1].get('type_line') != 'Card'):
            raise ValueError('unexpected source layout for Undercity // The Initiative')
        return {**record, 'card_faces': faces[:1]}
    return record


def acquire_source(source_spec, destination, cache=None):
    """Fetch the pinned Oracle source, optionally reusing a SHA-256-verified local cache."""
    checksum = releases.sha(source_spec['sha256'])
    if cache is None:
        releases.fetch(source_spec['url'], destination, checksum)
        return
    cache = Path(cache)
    if cache.is_file():
        if releases.digest(cache) != checksum:
            raise ValueError('cached Oracle source checksum mismatch')
        shutil.copyfile(cache, destination)
        return
    cache.mkdir(parents=True, exist_ok=True)
    cached = cache/checksum
    if cached.is_file():
        if releases.digest(cached) != checksum:
            raise ValueError('cached Oracle source checksum mismatch')
        shutil.copyfile(cached, destination)
        return
    with tempfile.NamedTemporaryFile(prefix='.fetch-', dir=cache, delete=False) as handle:
        pending = Path(handle.name)
    pending.unlink()
    try:
        releases.fetch(source_spec['url'], pending, checksum)
        pending.replace(cached)
    finally:
        if pending.exists():
            pending.unlink()
    shutil.copyfile(cached, destination)


def export_bundle(out, spec, meta, binaries, *, checkout=releases.ROOT, exporter=None,
                  print_quality=False, prior_print_bundle=None, source_cache=None):
    with tempfile.TemporaryDirectory() as directory:
        directory = Path(directory)
        source = directory/'oracle.source'
        acquire_source(spec['source'], source, source_cache)
        selected = records(source, spec['source'])
        expected = sum(len(r.get('card_faces', [r])) for r in selected)
        input_path, output_path = directory/'selected.json', directory/'outcomes.jsonl'
        input_path.write_bytes(releases.json_bytes(selected))
        subprocess.run([str(binaries/'native-export'), str(input_path), str(output_path)],
                       cwd=directory, env=releases.environment(), check=True)
        rows = [json.loads(line) for line in output_path.read_text().splitlines()]
        print_rows = releases.measure_print_quality(print_quality or prior_print_bundle, binaries, output_path, directory,
                                                    rows=rows, grammar=meta['grammar'], prior_dir=prior_print_bundle)
        if len(rows) != expected:
            raise ValueError('missing input face outcomes')
        releases.unchanged(meta, checkout)
        exporter_commit = meta['grammar']['commit']
        if exporter is not None:
            root, export_meta = exporter
            releases.unchanged(export_meta, root)
            exporter_commit = export_meta['grammar']['commit']
        releases.bundle(out, rows, meta, spec['source'], spec['revision'], exporter_commit, source,
                        features=releases.build_features(checkout), print_rows=print_rows,
                        prior_print_bundle=prior_print_bundle)
        if releases.verify(out)['tag'] != tag_for(spec, meta):
            raise ValueError('export identity differs from requested tag')


def export(out, *, tag=None, grammar_tag=None, root=releases.ROOT, **print_options):
    exporter = releases.metadata(root)
    spec = specification(tag, grammar_tag, root)
    with producer(spec['grammar_tag'], root) as (checkout, meta):
        export_bundle(out, spec, meta, releases.build(checkout), checkout=checkout, exporter=(root, exporter), **print_options)
