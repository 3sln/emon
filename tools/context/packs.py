"""Compile selected financial vocabularies into one local experimental binary."""
from argparse import ArgumentParser
from pathlib import Path
import gzip

from receipt import train
from vector_table import data, entries, extra, pack, unpack

PACKS = {
    'receipts': {'receipt'},
    'statements': {'bank_statement', 'credit_card_statement'},
    'invoices': {'invoice'},
    'finance': {'receipt', 'bank_statement', 'credit_card_statement', 'invoice',
                'utility_bill', 'quote', 'purchase_order', 'remittance_advice', 'payslip'},
}


def select(rows, packs, languages=()):
    # Compile the union once. Generic entries are shared by every financial pack.
    genres = set().union(*(PACKS[name] for name in packs))
    return [(t,r,g,l) for t,r,g,l in rows
            if (not g or g in genres)
            and (not l or not languages or l.split('-')[0] in languages)]


def inventory(root):
    fit, _ = data(root)
    # The CORD experiment did not infer languages. Do not invent them here.
    receipt = [(text,'sales_total' if role=='total' else role,'receipt','')
               for text,role in train(root/'cord-v2')]
    return entries(fit) + extra(root) + receipt


def compile_pack(rows, path):
    if not rows:
        raise ValueError('No matching senses')
    blob = pack(rows)
    path.write_bytes(blob)
    senses = unpack(path.read_bytes())
    print(path.name,len({s[0] for s in senses}),'keys',len(senses),'senses',
          len(blob),'bytes',len(gzip.compress(blob,mtime=0)),'gzip')
    return senses


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('data',type=Path)
    parser.add_argument('out',type=Path)
    parser.add_argument('--pack',action='append',choices=sorted(PACKS),required=True)
    parser.add_argument('--language',action='append',default=[])
    args = parser.parse_args()
    compile_pack(select(inventory(args.data),args.pack,args.language),args.out)
