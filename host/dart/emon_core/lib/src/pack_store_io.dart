/// The native pack store: a directory of verified packs and the `dart:io` download of them (DEVLOG D885, D896).
library;

import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:path/path.dart' as p;

import 'errors.dart';
import 'packs.dart';

/// Where the packs of a process live and how they are fetched. One per [Emon].
class PackStore implements PackBackend {
  PackStore({required this.dir, this.mode = PackMode.auto, List<String>? mirrors, bool replaceMirrors = false, HttpClient? client})
      : mirrors = mirrors ?? envMirrors() ?? const [],
        replaceMirrors = mirrors == null && envMirrors() != null ? true : replaceMirrors,
        _client = client;

  /// `<dir>/<pack id>/<file>`.
  @override
  final String dir;
  @override
  final PackMode mode;

  /// The app's own mirrors: a base (`<base>/sha256/<hex>`) or a template with `{sha}`, `{id}`, `{rev}`, `{file}`. They come after the default ones (the mirror, then the GitHub `packs` release),
  /// or, with [replaceMirrors], instead of them. `$EMON_PACKS_URL` (a comma list) is a list that replaces, unless the app names its own.
  final List<String> mirrors;
  final bool replaceMirrors;
  HttpClient? _client;
  final _events = StreamController<PackEvent>.broadcast();
  final _statusChanges = StreamController<PackStatus>.broadcast();
  final _status = <String, PackStatus>{};
  final _infos = <String, PackInfo>{};
  final _running = <CancelToken>{};

  @override
  Stream<PackEvent> get events => _events.stream;

  /// `$EMON_PACKS_URL` (a comma list), or null.
  static List<String>? envMirrors() {
    final list = parseMirrors(Platform.environment['EMON_PACKS_URL']);
    return list.isEmpty ? null : list;
  }

  @override
  List<String> urls(PackInfo pack, PackFile f) => packFileUrls(pack.id, pack.rev, f.name, f.sha256, app: mirrors, replace: replaceMirrors);

  // ---------------------------------------------------------------------------------------------- the status of each pack (D933)

  void setStatus(PackInfo pack, PackState state, {int done = 0, String? mirror, String reason = '', bool willRetry = false, bool byApp = false}) {
    final st = PackStatus(
      id: pack.id,
      rev: pack.rev,
      engine: pack.engine,
      state: state,
      done: done,
      total: pack.bytes,
      mirror: mirror ?? _status[pack.id]?.mirror ?? '',
      reason: reason,
      willRetry: willRetry,
      byApp: byApp,
    );
    if (state == PackState.ready) {
      _status.remove(pack.id);
    } else {
      _status[pack.id] = st;
    }
    if (!_statusChanges.isClosed) {
      _statusChanges.add(state == PackState.ready ? PackStatus(id: pack.id, rev: pack.rev, engine: pack.engine, state: state, done: pack.bytes, total: pack.bytes, byApp: byApp) : st);
    }
  }

  @override
  Stream<PackStatus> get statusChanges => _statusChanges.stream;

  @override
  PackStatus statusOf(PackInfo pack) {
    final held = _status[pack.id];
    if (held != null) return held;
    final ready = isInstalled(pack);
    return PackStatus(id: pack.id, rev: pack.rev, engine: pack.engine, state: ready ? PackState.ready : PackState.missing, done: ready ? pack.bytes : 0, total: pack.bytes);
  }

  @override
  PackSummary summary() {
    var active = 0, queued = 0, verifying = 0, done = 0, total = 0;
    for (final st in _status.values) {
      switch (st.state) {
        case PackState.downloading:
          active++;
        case PackState.queued:
          queued++;
        case PackState.verifying:
          verifying++;
        default:
          continue;
      }
      done += st.done;
      total += st.total;
    }
    return PackSummary(activeDownloads: active, queued: queued, verifying: verifying, done: done, total: total);
  }

  /// A provided pack's bytes are being checked, are good, or are not (for [Emon]'s hook handling).
  void markVerifying(PackInfo pack) => setStatus(pack, PackState.verifying, done: pack.bytes);
  void markReady(PackInfo pack) => setStatus(pack, PackState.ready);
  void markFailed(PackInfo pack, String reason) => setStatus(pack, PackState.failed, reason: reason);

  /// The directory of one revision of a pack in the store: a newer revision is written beside an older one, never over it.
  String revDir(PackInfo pack) => p.join(dir, '${pack.id}@${pack.rev}');

  /// Deletes the store's directories of revisions of [id] older than [rev]. Called only after [rev] is whole and verified; a newer revision and everything not `<id>@<number>` stays.
  static void pruneOlderRevs(String store, String id, int rev) {
    final d = Directory(store);
    if (!d.existsSync()) return;
    for (final e in d.listSync().whereType<Directory>()) {
      final name = p.basename(e.path);
      if (!name.startsWith('$id@')) continue;
      final r = int.tryParse(name.substring(id.length + 1));
      if (r != null && r < rev) e.deleteSync(recursive: true);
    }
  }

  @override
  bool get offline {
    final v = Platform.environment['EMON_OFFLINE'];
    return v != null && v.isNotEmpty && v != '0';
  }

  /// The mode that is in force: [PackMode.never] when `EMON_OFFLINE=1`.
  @override
  PackMode get effectiveMode => offline ? PackMode.never : mode;

  /// Whether every file of [pack] is in the store (and has its size; the C library verifies the bytes when it reads them).
  @override
  bool isInstalled(PackInfo pack) {
    for (final f in pack.files) {
      // `<id>@<rev>` is what the library wrote; `<id>` is what an app placed by hand
      var file = File(p.join(revDir(pack), f.name));
      if (!file.existsSync()) file = File(p.join(dir, pack.id, f.name));
      if (!file.existsSync() || file.lengthSync() != f.bytes) return false;
    }
    return true;
  }

  void emit(PackEvent e) {
    final pack = _infos[e.pack] ?? PackCatalog.byId(e.pack);
    if (pack != null) {
      final app = e.initiator == PackInitiator.app;
      switch (e.kind) {
        case PackEventKind.start:
        case PackEventKind.progress:
          // the last progress report of a file comes after its bytes were checked: the pack stays `verifying`
          if (_status[pack.id]?.state != PackState.verifying) setStatus(pack, PackState.downloading, done: e.done, byApp: app);
        case PackEventKind.done:
          setStatus(pack, PackState.ready, byApp: app);
        case PackEventKind.failed:
          setStatus(pack, PackState.failed, done: e.done, reason: e.message, willRetry: !e.message.contains('pack-hash-mismatch') && !e.message.contains('do not match'), byApp: app);
        case PackEventKind.cancelled:
          setStatus(pack, PackState.failed, done: e.done, reason: 'pack-fetch-cancelled:${pack.id}', byApp: app);
      }
    }
    if (!_events.isClosed) _events.add(e);
  }

  @override
  void cancelAll() {
    for (final t in List.of(_running)) {
      t.cancel();
    }
  }

  Future<void> close() async {
    cancelAll();
    _client?.close(force: true);
    _client = null;
    await _events.close();
    await _statusChanges.close();
  }

  /// Download [pack] into a staging directory under the store, every file verified (size and SHA-256), and answer that directory.
  /// Failure is an [EmonError] named `pack-fetch-failed:<id>`, `pack-hash-mismatch:<id>` or `pack-fetch-cancelled:<id>`.
  @override
  Future<String> fetchToStaging(PackInfo pack, {required PackInitiator initiator, CancelToken? cancel}) async {
    final token = cancel ?? CancelToken();
    _running.add(token);
    _infos[pack.id] = pack;
    setStatus(pack, PackState.queued, byApp: initiator == PackInitiator.app);
    final stage = Directory(p.join(dir, '.incoming', pack.id));
    try {
      if (stage.existsSync()) stage.deleteSync(recursive: true);
      stage.createSync(recursive: true);
      emit(PackEvent(PackEventKind.start, pack.id, pack.engine, 0, pack.bytes, initiator));
      var before = 0;
      for (final f in pack.files) {
        await _downloadFile(pack, f, File(p.join(stage.path, f.name)), initiator, token, before);
        before += f.bytes;
      }
      emit(PackEvent(PackEventKind.done, pack.id, pack.engine, pack.bytes, pack.bytes, initiator));
      return stage.path;
    } on EmonError catch (e) {
      emit(PackEvent(e.name.startsWith('pack-fetch-cancelled') ? PackEventKind.cancelled : PackEventKind.failed, pack.id, pack.engine, 0, pack.bytes, initiator, '${e.name}: ${e.message}'));
      if (stage.existsSync()) stage.deleteSync(recursive: true);
      rethrow;
    } finally {
      _running.remove(token);
    }
  }

  /// Move a staged pack into the store (atomic per file).
  @override
  void install(PackInfo pack, String stagingDir) {
    final dest = Directory(revDir(pack))..createSync(recursive: true);
    for (final f in pack.files) {
      final tmp = File(p.join(stagingDir, f.name));
      tmp.renameSync(p.join(dest.path, f.name));
    }
    final stage = Directory(stagingDir);
    if (stage.existsSync()) stage.deleteSync(recursive: true);
    // this revision is whole and verified: only now do the older ones go
    pruneOlderRevs(dir, pack.id, pack.rev);
  }

  Future<void> _downloadFile(PackInfo pack, PackFile f, File out, PackInitiator initiator, CancelToken token, int before) async {
    final urls = this.urls(pack, f);
    var last = 'no source';
    _client ??= HttpClient()..connectionTimeout = const Duration(seconds: 20);
    for (final url in urls) {
      if (token.isCancelled) throw EmonError('pack-fetch-cancelled:${pack.id}', 'the download was cancelled', EmonErrorCategory.io);
      setStatus(pack, PackState.downloading, done: before, mirror: url, byApp: initiator == PackInitiator.app);
      HttpClientRequest? req;
      void abort() => req?.abort();
      token.listen(abort);
      try {
        req = await _client!.getUrl(Uri.parse(url));
        final res = await req.close();
        if (res.statusCode != 200) {
          last = '$url answered ${res.statusCode}';
          await res.drain<void>();
          continue;
        }
        final sink = out.openWrite();
        final digestSink = _DigestSink();
        final hasher = sha256.startChunkedConversion(digestSink);
        var got = 0;
        var lastEmit = DateTime.fromMillisecondsSinceEpoch(0);
        await for (final chunk in res) {
          if (token.isCancelled) {
            await sink.close();
            if (out.existsSync()) out.deleteSync();
            throw EmonError('pack-fetch-cancelled:${pack.id}', 'the download was cancelled', EmonErrorCategory.io);
          }
          sink.add(chunk);
          hasher.add(chunk);
          got += chunk.length;
          final now = DateTime.now();
          if (now.difference(lastEmit).inMilliseconds >= 60) {
            lastEmit = now;
            emit(PackEvent(PackEventKind.progress, pack.id, pack.engine, before + got, pack.bytes, initiator));
          }
        }
        hasher.close();
        await sink.close();
        setStatus(pack, PackState.verifying, done: before + got, byApp: initiator == PackInitiator.app);
        if (got != f.bytes || digestSink.hex != f.sha256) {
          out.deleteSync();
          last = '$url gave other bytes than the catalogue pins (${f.name}: $got bytes)';
          continue;
        }
        emit(PackEvent(PackEventKind.progress, pack.id, pack.engine, before + got, pack.bytes, initiator));
        return;
      } on EmonError {
        rethrow;
      } on Object catch (e) {
        if (token.isCancelled) throw EmonError('pack-fetch-cancelled:${pack.id}', 'the download was cancelled', EmonErrorCategory.io);
        last = '$url: $e';
        if (out.existsSync()) out.deleteSync();
      } finally {
        token.unlisten(abort);
      }
    }
    final mismatch = last.contains('other bytes');
    throw EmonError(mismatch ? 'pack-hash-mismatch:${pack.id}' : 'pack-fetch-failed:${pack.id}', last, EmonErrorCategory.io);
  }

  /// Verify a provided file or directory against the catalogue (the same check the library makes) and stage it, so the library can install it.
  static Future<String?> verifyProvided(PackInfo pack, {Uint8List? bytes, String? path, required String stagingRoot}) async {
    final stage = Directory(p.join(stagingRoot, '.provided', pack.id));
    if (stage.existsSync()) stage.deleteSync(recursive: true);
    stage.createSync(recursive: true);
    for (final f in pack.files) {
      Uint8List data;
      if (bytes != null) {
        if (pack.files.length != 1) return null;
        data = bytes;
      } else if (path != null) {
        final fs = FileSystemEntity.isDirectorySync(path) ? File(p.join(path, f.name)) : File(path);
        if (!fs.existsSync()) return null;
        data = fs.readAsBytesSync();
      } else {
        return null;
      }
      if (data.length != f.bytes || sha256.convert(data).toString() != f.sha256) return null;
      File(p.join(stage.path, f.name)).writeAsBytesSync(data);
    }
    return stage.path;
  }
}

class _DigestSink implements Sink<Digest> {
  String hex = '';
  @override
  void add(Digest data) => hex = data.toString();
  @override
  void close() {}
}

