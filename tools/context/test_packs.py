import unittest
from packs import select


class Selection(unittest.TestCase):
    def test_union_and_fallback(self):
        rows = [('total','sale','receipt','en-US'),('summa','sale','receipt','sv'),
                ('date','date','',''),('moms','tax','','sv-SE'),
                ('saldo','balance','bank_statement','sv')]
        self.assertEqual(select(rows,['receipts'],['sv']),rows[1:4])
        self.assertEqual(select(rows,['receipts','finance','statements']),rows)
        self.assertEqual(select(rows,['statements'],['en']),[rows[2]])
