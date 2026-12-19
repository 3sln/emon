"""Train an int8 linear embedding against shared role vectors by cosine loss."""
from pathlib import Path
import sys
import json
import numpy as np

from tiny import features, quantize, unit
from vector_table import context, data, entries, extra, hints


def forward(x):
    norm = np.maximum(np.linalg.norm(x,axis=1,keepdims=True),1e-8)
    return x/norm,norm


def backward(grad,z,norm):
    return (grad - z*(grad*z).sum(axis=1,keepdims=True))/norm


def run(rows, test, predicted, width, dim, seed):
    roles = sorted({r for _,r,_,_ in rows})
    dims = sorted(set().union(*(context(g,l) for _,_,g,l in rows)))
    def encode(samples):
        words = features([t for t,_,_,_ in samples],width)
        ctx = unit(np.array([[float(k in context(g,l)) for k in dims]
                             for _,_,g,l in samples]))
        return np.column_stack((words,.5*ctx)).astype('f')

    # Drop context on alternate updates, so missing hints are trained as well.
    x = encode(rows)
    gram = x @ x.T
    plain = x[:,:width] @ x[:,:width].T
    y = np.eye(len(roles),dtype='f')[[roles.index(r) for _,r,_,_ in rows]]
    rng = np.random.default_rng(seed)
    w0 = rng.normal(0,.1,(x.shape[1],dim)).astype('f')
    prototypes = rng.normal(0,.1,(len(roles),dim)).astype('f')
    # Represent the projection update in the span of training rows.
    full = np.zeros((len(x),dim),'f')
    bare = full.copy()
    init = x @ w0
    init0 = x[:,:width] @ w0[:width]
    q = encode(test)
    modes = {'oracle':q, 'predicted':encode(predicted), 'missing':q.copy()}
    modes['missing'][:,width:] = 0
    actual = np.array([r for _,r,_,_ in test])
    unique = np.unique([(t,r) for t,r,_,_ in test],axis=0,return_index=True)[1]
    for step in range(1,101):
        rich = step%2 == 0
        hidden = (init + gram @ full + plain @ bare if rich else init0 + plain @ (full+bare))
        z,nz = forward(hidden)
        p,np_ = forward(prototypes)
        logits = 10*z @ p.T
        prob = np.exp(logits - logits.max(axis=1,keepdims=True))
        grad = (prob / prob.sum(axis=1,keepdims=True) - y) * (10/len(x))
        update = .25*backward(grad @ p,z,nz)
        if rich:
            full -= update
        else:
            bare -= update
        prototypes -= .25*backward(grad.T @ z,p,np_)
        if step not in (10,100):
            continue
        w = w0 + x.T @ full
        w[:width] += x[:,:width].T @ bare
        payload = quantize(np.vstack((w,prototypes)))
        header = json.dumps([width,dim,roles,dims],separators=(',',':')).encode()
        decoded = (np.frombuffer(payload[:-4*dim],dtype='i1').reshape(-1,dim)
                   * np.frombuffer(payload[-4*dim:],dtype='<f4'))
        result = {}
        for mode,inputs in modes.items():
            sim = unit(inputs @ decoded[:len(w)]) @ unit(decoded[len(w):]).T
            hit = np.array(roles)[sim.argmax(axis=1)] == actual
            result[mode] = (int(hit.sum()),int(hit[unique].sum()))
        yield step,len(header)+len(payload),result


if __name__ == '__main__':
    root = Path(sys.argv[1])
    fit,docs = data(root)
    test = entries(docs)
    predictions = list(zip(*hints(fit,docs)))
    predicted = [(t,r,g,l) for d,(g,l) in zip(docs,predictions) for t,r,_,_ in entries([d])]
    for rows in (entries(fit),entries(fit)+extra(root)):
        for width,dim in ((512,16),(2048,32),(8192,64)):
            runs = [list(run(rows,test,predicted,width,dim,seed)) for seed in (1,2,3)]
            for step in (0,1):
                steps,size,sample = runs[0][step]
                print(len(rows),width,dim,steps,size,
                      {k:[r[step][2][k] for r in runs] for k in sample},flush=True)
