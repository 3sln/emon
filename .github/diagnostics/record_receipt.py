from ctypes import CDLL, POINTER, Structure, byref, c_char_p, c_int32, c_size_t, c_uint32, c_uint64, c_void_p, string_at
from pathlib import Path
import os
import sys

class Range(Structure):
    _fields_ = [('offset', c_uint64), ('length', c_uint64)]

class Step(Structure):
    _fields_ = [('ranges', POINTER(Range)), ('nranges', c_size_t),
                ('requests', c_void_p), ('nrequests', c_size_t),
                ('cells', c_void_p), ('ncells', c_size_t)]

class Error(Structure):
    _fields_ = [('code', c_int32), ('name', c_char_p), ('message', c_char_p)]

class Buffer(Structure):
    _fields_ = [('data', c_void_p), ('len', c_size_t)]

class File(Structure):
    _fields_ = [('name', c_char_p), ('data', c_void_p), ('len', c_size_t)]

class Transcript(Structure):
    _fields_ = [('files', POINTER(File)), ('n', c_size_t)]

library, adapter, source, output = map(Path, sys.argv[1:5])
output.mkdir(parents=True, exist_ok=True)
if os.name == 'nt':
    lib_path = os.add_dll_directory(str(library.parent.resolve()))
    adapter_path = os.add_dll_directory(str(adapter.parent.resolve()))
api = CDLL(str(library.resolve()))

def bind(name, *parameters, returns=c_int32):
    f = getattr(api, 'emon_' + name)
    f.argtypes = list(parameters)
    f.restype = returns
    return f

p, pp, errp, bufp = c_void_p, POINTER(c_void_p), POINTER(Error), POINTER(Buffer)
error = Error()
def require(result):
    if result < 0:
        raise RuntimeError((result, error.name, error.message))
    return result

engines = p()
require(bind('engines_new', pp, errp)(byref(engines), byref(error)))
require(bind('engines_packs', p, c_char_p, c_int32, errp)(engines, str(output/'packs').encode(), 1, byref(error)))
require(bind('engines_load', p, c_char_p, c_char_p, errp)(engines, str(adapter.resolve()).encode(), None, byref(error)))
session = p()
opts = b'ocr=always\nocr-engine=tesseract\nrecord=1\nkeep-evidence=1\n'
buf = source.read_bytes()
require(bind('open', c_uint64, c_uint32, c_uint32, p, p, c_size_t, c_char_p, pp, errp)(
    len(buf), 0, 0, engines, None, 0, opts, byref(session), byref(error)))
step = bind('step', p, POINTER(Step), errp)
give = bind('provide', p, c_uint64, c_char_p, c_size_t, errp)
free = bind('free_step', POINTER(Step), returns=None)
while True:
    result = Step()
    status = require(step(session, byref(result), byref(error)))
    if not status:
        break
    assert status == 1 and result.nranges, (status, result.nrequests)
    for span in result.ranges[:result.nranges]:
        give(session, span.offset, buf[span.offset:span.offset+span.length], span.length, byref(error))
    free(byref(result))
model = p()
require(bind('finish', p, pp, errp)(session, byref(model), byref(error)))
for kind in ('html', 'json', 'evidence'):
    value = Buffer()
    mode = {'html': (c_char_p, None), 'json': (c_int32, 0)}.get(kind)
    if mode:
        require(bind('model_'+kind, p, mode[0], bufp, errp)(model, mode[1], byref(value), byref(error)))
    else:
        require(bind('model_'+kind, p, bufp, errp)(model, byref(value), byref(error)))
    (output/f'model.{kind}').write_bytes(string_at(value.data, value.len))
    bind('free_buf', bufp, returns=None)(byref(value))
transcript = Transcript()
require(bind('transcript', p, POINTER(Transcript), errp)(session, byref(transcript), byref(error)))
dest = output/'transcript'
dest.mkdir()
for f in transcript.files[:transcript.n]:
    (dest/f.name.decode()).write_bytes(string_at(f.data, f.len))
bind('free_files', POINTER(Transcript), returns=None)(byref(transcript))
bind('free_model', p, returns=None)(model)
bind('close', p, returns=None)(session)
bind('engines_free', p, returns=None)(engines)
