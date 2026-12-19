import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import lexicon

HEADER = '# Names.\n@list names\n@prefix name_\n@sem String::$text\n\n'


class LexiconTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        tables = self.root/'grammar/lexicon'
        tables.mkdir(parents=True)
        (self.root/'grammar/syntax').mkdir()
        (self.root/'grammar/syntax/labels.ebnf').write_text(
            'labels ::= offer\n/* @sem () */\noffer ::= "tempting" "offer"\n')
        for table in lexicon.TABLES:
            (tables/f'{table}.txt').write_text(HEADER)
        (tables/'flavor-words.txt').write_text(HEADER+'Acid Breath\n# Two spellings exist.\nThrow ...\n')
        for kind, names in {'subtypes': 'Elf,\n    Wizard', 'counters': 'ChargeCounter'}.items():
            path, enum = lexicon.MODEL[kind]
            (self.root/path).parent.mkdir(parents=True, exist_ok=True)
            (self.root/path).write_text(f'pub enum {enum} {{\n    {names},\n}}\n')

    def card(self, text, **fields):
        return {'name': 'New Card', 'oracle_text': text, 'type_line': 'Creature — Elf', **fields}

    def missing(self, *cards):
        return lexicon.missing(self.root, {'data': list(cards)})

    def test_a_heading_is_an_ability_word_only_when_the_card_says_so(self):
        found = self.missing(self.card('Landfall — Draw a card.\nIce Breath — Draw a card.',
                                       keywords=['Landfall']))
        self.assertEqual(found, {'ability-words': {'Landfall': 'New Card'},
                                 'flavor-words': {'Ice Breath': 'New Card'}})

    def test_known_names_and_other_dashes_are_not_missing(self):
        self.assertEqual(self.missing(self.card(
            'Acid Breath — Draw a card.\nTempting offer — Draw a card.\nI, II — Draw a card.\n'
            '1 or 2 — Draw a card.\nWard—Pay 2 life.\n(Reminder — text.)')), {})

    def test_names_of_related_cards_and_tokens_are_found_where_the_text_names_them(self):
        parts = [{'name': 'Old Friend', 'component': 'combo_piece'},
                 {'name': 'Tiny Elf', 'component': 'token'},
                 {'name': 'Unrelated', 'component': 'combo_piece'}]
        found = self.missing(self.card('Partner with Old Friend\nCreate a token named Tiny Elf.',
                                       all_parts=parts))
        self.assertEqual(found, {'card-names': {'Old Friend': 'New Card'},
                                 'token-names': {'Tiny Elf': 'New Card'}})

    def test_new_types_and_counters_are_reported_for_the_model(self):
        found = self.missing(self.card('Put a charge counter and a glow counter on it.',
                                       type_line='Creature — Elf Moth'))
        self.assertEqual(found, {'subtypes': {'Moth': 'New Card'}, 'counters': {'glow': 'New Card'}})

    def test_entries_are_added_in_order_and_comments_stay_with_their_line(self):
        table = self.root/'grammar/lexicon/flavor-words.txt'
        lexicon.add(table, ['Zeal', 'Ice Breath'])
        self.assertEqual(table.read_text(), HEADER+'Acid Breath\nIce Breath\n'
                         '# Two spellings exist.\nThrow ...\nZeal\n')

    def test_the_command_reads_a_scryfall_file(self):
        cards = self.root/'set.json'
        cards.write_text(json.dumps([self.card('Acid Breath — Draw a card.')]))
        found = subprocess.run([sys.executable, lexicon.__file__, 'missing', cards],
                               check=True, capture_output=True, text=True)
        self.assertEqual(found.stdout, 'The tables already have every name.\n')


if __name__ == '__main__':
    unittest.main()
