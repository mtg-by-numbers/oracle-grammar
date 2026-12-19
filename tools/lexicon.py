#!/usr/bin/env python3
"""Find the names a new set needs in grammar/lexicon, and add them.

`missing CARDS.json` reads Scryfall card objects (a bulk file, or a search result's `data`)
and prints each name the tables lack under the file it belongs in. `--write` adds them.
Subtypes and counters belong to the model, so those are only reported.
"""
import argparse
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent.parent
TABLES = ('ability-words', 'card-names', 'flavor-words', 'token-names')
# Where the model names what the grammar spells.
MODEL = {'subtypes': ('crates/oracle-ir/src/vocabulary/sub_type.rs', 'SubType'),
         'counters': ('crates/oracle-ir/src/counter.rs', 'CounterName')}
# A heading before a dash, after any bullet or Station level.
HEADING = re.compile(r'^(?:• |\d+\+ \| )?([^\n"(){}:.—|]+[!?.]*) — (?=\S)', re.M)
# Chapter numbers, die results and ability costs also stand before a dash.
NOT_A_NAME = re.compile(r'[IVX]+(?:, [IVX]+)*|[+−-]?\d+(?: or \d+)?')
LONGEST_HEADING = 8
NAMED = re.compile(r'\b(?:named|[Pp]artner with) ')
COUNTER = re.compile(r"\b([a-z][a-z'-]+) counters?\b")
TYPES = {'Artifact', 'Battle', 'Conspiracy', 'Creature', 'Dungeon', 'Enchantment', 'Instant', 'Kindred',
         'Land', 'Phenomenon', 'Plane', 'Planeswalker', 'Scheme', 'Sorcery', 'Tribal', 'Vanguard'}


def entries(path):
    """The spellings a table lists."""
    lines = (line.strip() for line in path.read_text(encoding='utf-8').split('\n'))
    return [line for line in lines if line and not line.startswith(('#', '@'))]


def variants(root, kind):
    path, enum = MODEL[kind]
    text = (root/path).read_text(encoding='utf-8')
    body = text[text.index(f'pub enum {enum} {{'):]
    return {found.lower() for found in re.findall(r'^\s*([A-Z]\w*),\s*$', body[:body.index('\n}')], re.M)}


def key(text):
    return re.sub(r"[^\w]|_", '', text).lower()


def syntax_words(root):
    """Every literal the syntax modules spell, so a heading with its own rule is not missing."""
    literal = re.compile(r'"((?:[^"\\]|\\.)*)"|\'[^\']*\'|/\*.*?\*/', re.S)
    phrases = set()
    for path in sorted((root/'grammar/syntax').glob('*.ebnf')):
        run, at = [], 0
        text = path.read_text(encoding='utf-8')
        for match in literal.finditer(text):
            if text[at:match.start()].strip() or match.group(1) is None:
                phrases.add(key(' '.join(run)))
                run = []
            if match.group(1) is not None:
                run.append(match.group(1))
                phrases.add(key(' '.join(run)))
            at = match.end()
        phrases.add(key(' '.join(run)))
    return phrases


def faces(cards):
    for card in cards.get('data', []) if isinstance(cards, dict) else cards:
        for face in card.get('card_faces') or [card]:
            yield card, face


def missing(root, cards):
    """The spellings each table lacks, with a card that uses each."""
    known = {table: {key(entry) for entry in entries(root/f'grammar/lexicon/{table}.txt')}
             for table in TABLES}
    names = known['card-names'] | known['token-names']
    subtypes = variants(root, 'subtypes')
    counters = {name.removesuffix('counter') for name in variants(root, 'counters')}
    spelled = syntax_words(root)
    headings = known['ability-words'] | known['flavor-words'] | spelled
    found = {table: {} for table in (*TABLES, *MODEL)}
    for card, face in faces(cards):
        name, text = face.get('name', ''), face.get('oracle_text') or ''
        plain = re.sub(r'\([^()]*\)', '', text)
        keywords = {key(word) for word in card.get('keywords') or []}
        line = face.get('type_line') or ''
        # A dungeon's rooms are card text of their own, not flavor words.
        for heading in [] if line.startswith('Dungeon') else HEADING.findall(plain):
            heading = heading.strip()
            if (key(heading) not in headings and not NOT_A_NAME.fullmatch(heading)
                    and len(heading.split()) <= LONGEST_HEADING):
                table = 'ability-words' if key(heading) in keywords else 'flavor-words'
                found[table].setdefault(heading, name)
        for part in card.get('all_parts') or []:
            other = part['name']
            if key(other) in names or key(other) in spelled or other == name:
                continue
            used = re.compile(re.escape(other)+r'\b')
            if any(used.match(plain, match.end()) for match in NAMED.finditer(plain)):
                table = 'token-names' if part.get('component') == 'token' else 'card-names'
                found[table].setdefault(other, name)
        for word in COUNTER.findall(plain):
            # A word the syntax spells is a keyword counter, or a word such as `that`.
            if key(word) not in counters and key(word) not in spelled:
                found['counters'].setdefault(word, name)
        if ' — ' in line and not card.get('layout', '').startswith(('token', 'art')):
            whole = key(line.split(' — ', 1)[1])
            for word in line.split(' — ', 1)[1].split():
                if key(word) not in subtypes and whole not in subtypes and word not in TYPES:
                    found['subtypes'].setdefault(word, name)
    return {table: rows for table, rows in found.items() if rows}


def add(path, spellings):
    """Add entries in alphabetical order, after the header and beside their neighbors."""
    lines = path.read_text(encoding='utf-8').rstrip('\n').split('\n')
    for spelling in spellings:
        at = len(lines)
        for index, line in enumerate(lines):
            if line and not line.startswith(('#', '@')) and key(line) > key(spelling):
                at = index
                while lines[at-1].startswith('#'):  # a comment belongs to the line below it
                    at -= 1
                break
        lines.insert(at, spelling)
    path.write_text('\n'.join(lines)+'\n', encoding='utf-8')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('missing', help='names a card file uses that the tables lack')
    command.add_argument('cards', type=Path)
    command.add_argument('--write', action='store_true', help='add them to the tables')
    args = parser.parse_args()
    found = missing(ROOT, json.loads(args.cards.read_text(encoding='utf-8')))
    for table, rows in found.items():
        model = table in MODEL
        print(' '.join(MODEL[table]) if model else f'grammar/lexicon/{table}.txt')
        for spelling, card in sorted(rows.items()):
            print(f'  {spelling}    ({card})')
        if args.write and not model:
            add(ROOT/f'grammar/lexicon/{table}.txt', rows)
    if not found:
        print('The tables already have every name.')


if __name__ == '__main__':
    main()
