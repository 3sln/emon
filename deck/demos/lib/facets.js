// Keep repeated keys. A facet addresses exactly one record on its owner.
export function facets({ document, index }) {
  const nodes = new Map();
  function visit(node) {
    if (node.id != null) nodes.set(node.id, node);
    node.children?.forEach(visit);
    node.inlines?.forEach(visit);
  }
  visit(document.body);
  document.furniture.forEach(visit);
  return index.facets.map(({ key, node, metadata }) => {
    const record = nodes.get(node)?.metadata?.[metadata];
    if (!record) throw new Error(`Missing metadata ${metadata} on node ${node}`);
    return { key, node, record };
  });
}

// The catalog predates the more specific role names. Choose by role alone,
// before comparing the printed value with the reference.
const roles = { date: ['issue_date', 'date'], total: ['total', 'amount_due'], balance: ['closing_balance', 'balance'] };
const norm = (s) => s.normalize('NFKC').replace(/\s/g, '').replace('−', '-');
export function compare(entries, expect) {
  return Object.entries(expect).map(([key, expected]) => {
    const value = (roles[key] || [key]).map(role =>
      entries.find(e => e.key === role && e.record.kind === 'field')?.record.value
    ).find(v => v != null);
    return { key, expected, value, hit: value != null && norm(value) === norm(expected) };
  });
}
