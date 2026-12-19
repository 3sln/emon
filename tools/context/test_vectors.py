import unittest

import numpy as np

from vector_table import Table, normalized, pack, unpack
from learn_context import run


class VectorTests(unittest.TestCase):
    def setUp(self):
        self.rows = [('balance','balance:new','bank_statement','en-US'),
                     ('balance','payable_total','invoice','en-US'),
                     ('saldo','balance:new','','es')]

    def test_shared_context_and_multiple_senses(self):
        table = Table(self.rows)
        v = table.vector('balance','bank_statement','en-US')
        self.assertGreater(v['balance:new'],v['payable_total'])
        self.assertEqual(len(table.keys),2)
        self.assertEqual(len(table.senses),3)
        self.assertEqual(table.codebook.nbytes,64)
        self.assertEqual(unpack(pack(self.rows*2))[self.rows[0]],2)

    def test_fallback_order_and_typo(self):
        table = Table(self.rows)
        def score(genre,language):
            return table.vector('ba1ance',genre,language)['balance:new']
        self.assertGreater(score('bank_statement','en-US'),score('credit_card_statement','en-US'))
        self.assertGreater(score('credit_card_statement','en-US'),score('',''))
        self.assertGreater(score('',''),score('invoice','de-DE'))

    def test_vectors_have_unit_length_or_zero(self):
        m = normalized(np.array([[0.,0.],[1.,2.]]))
        np.testing.assert_allclose(np.linalg.norm(m,axis=1),[0.,1.])

    def test_quantized_evaluation(self):
        test = [('saldoo','balance:new','','es')]
        checkpoints = list(run(self.rows,test,test,32,4,1))
        self.assertEqual([n for n,_,_ in checkpoints],[10,100])
        self.assertEqual(checkpoints[0][1],checkpoints[1][1])


if __name__ == '__main__':
    unittest.main()
