// D933 without the native library: the pack store's URLs and order, the status of a pack through a download from a local server (the first mirror is down, the second serves it),
// a corrupt download that ends failed with a reason, bytes the app provides, and revisions pruned only after the new one is verified.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:emon_core/emon_core.dart';
import 'package:path/path.dart' as p;
import 'package:test/test.dart';

PackInfo pack(int rev, Uint8List body) => PackInfo(
      id: 'tess-test',
      rev: rev,
      engine: 'tesseract',
      kind: 'recognizer',
      languages: const ['eng'],
      scripts: const ['Latn'],
      licence: 'Apache-2.0',
      files: [PackFile('x.bin', sha256.convert(body).toString(), body.length)],
    );

Future<(HttpServer, List<String>)> serve(Uint8List Function() body) async {
  final hits = <String>[];
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  server.listen((req) async {
    hits.add(req.uri.path);
    if (req.uri.path.startsWith('/down')) {
      req.response.statusCode = 404;
    } else {
      final b = body();
      req.response.contentLength = b.length;
      req.response.add(b);
    }
    await req.response.close();
  });
  return (server, hits);
}

String line(PackStatus s, String base) {
  var l = s.state.name;
  if (s.state == PackState.downloading && s.mirror.isNotEmpty) l += '@${s.mirror.replaceFirst(base, 'HOST')}';
  if (s.state == PackState.failed) l += ':${s.reason.split(':').first}:${s.willRetry}';
  return l;
}

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('emon-pack-status-'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('the URLs of a file: the default mirrors first, then the app\'s, which may replace them', () {
    const sha = '7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2';
    final r2 = 'https://emon-packs.3sln.com/sha256/$sha';
    const gh = 'https://github.com/3sln/emon/releases/download/packs/tess-fast-eng@1-eng.traineddata';
    expect(packFileUrls('tess-fast-eng', 1, 'eng.traineddata', sha), [r2, gh]);
    expect(packFileUrls('tess-fast-eng', 1, 'eng.traineddata', sha, app: ['https://cdn.example/p/', 'https://x.example/{id}/{rev}/{file}?h={sha}']),
        [r2, gh, 'https://cdn.example/p/sha256/$sha', 'https://x.example/tess-fast-eng/1/eng.traineddata?h=$sha']);
    expect(packFileUrls('tess-fast-eng', 1, 'eng.traineddata', sha, app: ['https://cdn.example/p'], replace: true), ['https://cdn.example/p/sha256/$sha']);
    final real = PackCatalog.byId('tess-fast-eng')!;
    final store = PackStore(dir: tmp.path, mirrors: ['https://cdn.example/p']);
    expect(store.urls(real, real.files.single), [r2, gh, 'https://cdn.example/p/sha256/$sha']);
  });

  test('a download goes queued, downloading (from the second mirror), verifying, ready; a corrupt one ends failed with a reason', () async {
    final good = Uint8List.fromList(utf8.encode('a pack file ' * 5000));
    var body = good;
    final (server, hits) = await serve(() => body);
    final base = 'http://127.0.0.1:${server.port}';
    final pk = pack(1, good);
    final store = PackStore(dir: tmp.path, mirrors: ['$base/down/{id}', '$base/good/{sha}'], replaceMirrors: true);
    final seq = <String>[];
    store.statusChanges.listen((s) {
      final l = line(s, base);
      if (seq.isEmpty || seq.last != l) seq.add(l);
    });
    expect(store.statusOf(pk).state, PackState.missing);
    final staged = await store.fetchToStaging(pk, initiator: PackInitiator.app);
    store.install(pk, staged);
    await Future<void>.delayed(Duration.zero);
    expect(seq, ['queued', 'downloading', 'downloading@HOST/down/tess-test', 'downloading@HOST/good/${pk.files.single.sha256}', 'verifying', 'ready']);
    expect(hits, ['/down/tess-test', '/good/${pk.files.single.sha256}']);
    expect(store.statusOf(pk).state, PackState.ready);
    expect(store.summary().isBusy, isFalse);
    expect(File(p.join(tmp.path, 'tess-test@1', 'x.bin')).existsSync(), isTrue);

    // revision 2 is corrupt on the wire: failed with a reason, it will retry, and revision 1 is still there
    final good2 = Uint8List.fromList(utf8.encode('a newer pack file ' * 5000));
    final pk2 = pack(2, good2);
    body = Uint8List.fromList(good2.reversed.toList());
    seq.clear();
    await expectLater(store.fetchToStaging(pk2, initiator: PackInitiator.library), throwsA(isA<EmonError>()));
    await Future<void>.delayed(Duration.zero);
    expect(seq.last, 'failed:pack-hash-mismatch:false');
    expect(store.statusOf(pk2).reason, contains('other bytes'));
    expect(store.summary().isBusy, isFalse);
    expect(Directory(p.join(tmp.path, 'tess-test@1')).existsSync(), isTrue, reason: 'a failed download deletes nothing');

    // revision 2 verifies: only now does revision 1 go
    body = good2;
    final staged2 = await store.fetchToStaging(pk2, initiator: PackInitiator.library);
    expect(Directory(p.join(tmp.path, 'tess-test@1')).existsSync(), isTrue, reason: 'verified but not yet installed');
    store.install(pk2, staged2);
    expect(Directory(p.join(tmp.path, 'tess-test@1')).existsSync(), isFalse);
    expect(File(p.join(tmp.path, 'tess-test@2', 'x.bin')).existsSync(), isTrue);
    await store.close();
    await server.close(force: true);
  });

  test('provided bytes go verifying, then ready or failed; only older revisions of that pack are pruned', () async {
    final good = Uint8List.fromList(utf8.encode('provided ' * 1000));
    final pk = pack(1, good);
    final store = PackStore(dir: tmp.path);
    final seq = <String>[];
    store.statusChanges.listen((s) => seq.add(line(s, '')));
    store.markVerifying(pk);
    expect(await PackStore.verifyProvided(pk, bytes: good, stagingRoot: tmp.path), isNotNull);
    store.markReady(pk);
    store.markVerifying(pk);
    expect(await PackStore.verifyProvided(pk, bytes: Uint8List.fromList(good.reversed.toList()), stagingRoot: tmp.path), isNull);
    store.markFailed(pk, 'pack-hash-mismatch:tess-test');
    await Future<void>.delayed(Duration.zero);
    expect(seq, ['verifying', 'ready', 'verifying', 'failed:pack-hash-mismatch:false']);

    for (final d in ['tess-test@1', 'tess-test@2', 'tess-test@3', 'tess-testx@1', 'tess-osd@1', 'tess-test']) {
      Directory(p.join(tmp.path, 'prune', d)).createSync(recursive: true);
    }
    PackStore.pruneOlderRevs(p.join(tmp.path, 'prune'), 'tess-test', 2);
    final left = Directory(p.join(tmp.path, 'prune')).listSync().map((e) => p.basename(e.path)).toList()..sort();
    expect(left, ['tess-osd@1', 'tess-test', 'tess-test@2', 'tess-test@3', 'tess-testx@1']);
    await store.close();
  });
}
