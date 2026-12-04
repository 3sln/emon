const DECIMAL = /^(?:\p{Sc}[ \t]*)?\p{Nd}{1,9}[.,]\p{Nd}{2}[ \t]*(?![\s\S])/u;
const ITEM_COUNT = /^\p{Nd}{1,4}(?![\s\S])/u;
const ITEM_HEADING = /^[IT]TEMS(?![\s\S])/iu;
const WORD = /^[\p{L}\p{M}]{2,24}(?![\s\S])/u;
const ARTICLE_TOTAL = /^(\p{Nd}{1,3}[ \t]+ART[.,][ \t]+)([\p{L}\p{M}]{2,24}[ \t]+A[ \t]+PAGAR)(?![\s\S])/iu;

// The digits establish the shapes of the adjacent fields. No value is parsed.
function itemTotal(candidate, parent, node, chars, breaks) {
  if (parent?.kind !== 'row' || parent.children.length !== 2 || parent.children[0] !== node) return undefined;
  const amount = parent.children[1];
  if (amount?.kind !== 'cell' || typeof amount.text !== 'string' || !DECIMAL.test(amount.text)) return undefined;
  const [itemStart, countStart] = breaks;
  const text = chars.slice(0, itemStart).join('').replace(/[ \t]+$/u, '');
  const heading = chars.slice(itemStart, countStart).join('').replace(/[ \t]+$/u, '');
  const labelAndItem = chars.slice(0, countStart).join('').replace(/[ \t]+$/u, '');
  if (candidate.text !== labelAndItem || !WORD.test(text) || !ITEM_HEADING.test(heading)
      || !ITEM_COUNT.test(chars.slice(countStart).join(''))) return undefined;
  return { text, start: 0, length: [...text].length };
}

function articleTotal(candidate, chars, breaks) {
  const [amountStart] = breaks;
  const beforeAmount = chars.slice(candidate.length, amountStart).join('');
  if (amountStart <= candidate.length || !/^[ \t]*[:：][ \t]*(?![\s\S])/u.test(beforeAmount)
      || !DECIMAL.test(chars.slice(amountStart).join(''))) return undefined;
  const match = candidate.text.match(ARTICLE_TOTAL);
  if (!match) return undefined;
  const [, prefix, text] = match;
  return { text, start: [...prefix].length, length: [...text].length };
}

/** Find a printed label inside an ordinary candidate using receipt layout evidence. */
export function receiptLabelSubspan(candidate, document) {
  const { kind, path } = candidate;
  if ((kind !== 'cell' && kind !== 'paragraph') || candidate.start !== 0 || !path?.length || !document?.body) {
    return undefined;
  }
  if (kind === 'cell' && document.profile !== 'thermal-receipt') return undefined;
  let node = document.body;
  let parent;
  for (const index of path) {
    parent = node;
    node = parent.children?.[index];
    if (!node) return undefined;
  }
  const { text, textBreaks: breaks } = node;
  if (node.kind !== kind || node.id !== candidate.nodeId || typeof text !== 'string' || /[\r\n]/u.test(text)
      || !Array.isArray(breaks) || breaks.length !== (kind === 'cell' ? 2 : 1)) return undefined;
  const chars = [...text];
  if (Array.from(breaks).some((offset, i) => !Number.isSafeInteger(offset)
      || offset <= (i ? breaks[i - 1] : 0) || offset >= chars.length)
      || chars.slice(0, candidate.length).join('') !== candidate.text) return undefined;

  return kind === 'cell'
    ? itemTotal(candidate, parent, node, chars, breaks)
    : articleTotal(candidate, chars, breaks);
}
