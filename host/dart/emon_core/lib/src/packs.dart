/// Model packs (DEVLOG D885, D896): the model files an OCR engine reads with, content-addressed and SHA-256-pinned.
///
/// A pack is never part of a package. The turnkey packages fetch what a conversion needs on first use, from a mirror, with the platform's own
/// HTTPS stack and trust store (`dart:io`), and the C library verifies every byte against the catalogue's SHA-256 before an engine reads it,
/// wherever it came from. App code can steer all of it: [Packs.ensure] fetches ahead of time, [PackNeededHook] decides what to do about a
/// pack a conversion lacks (fetch it, provide your own bytes, decline, substitute another engine), and [Packs.events] is one stream of
/// progress for every download.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'errors.dart';
import 'options.dart' show OcrEngine;
import 'packs.g.dart';

/// One file of a pack: its name and what it must hash to.
class PackFile {
  const PackFile(this.name, this.sha256, this.bytes);

  final String name;

  /// Lower-case hex.
  final String sha256;
  final int bytes;
}

/// A pack of the catalogue (`release/packs/packs.edn`).
class PackInfo {
  const PackInfo({
    required this.id,
    required this.rev,
    required this.engine,
    required this.kind,
    required this.languages,
    required this.scripts,
    required this.licence,
    required this.files,
  });

  /// `tess-fast-eng`.
  final String id;
  final int rev;

  /// The engine it is for: `tesseract`, `ppocr`.
  final String engine;

  /// `recognizer`, `osd`, `detector`, `classifier`, `lexicon`.
  final String kind;

  /// The languages (emon's codes) and scripts (ISO 15924) it reads.
  final List<String> languages;
  final List<String> scripts;
  final String licence;
  final List<PackFile> files;

  int get bytes => files.fold(0, (a, f) => a + f.bytes);

  @override
  String toString() => 'PackInfo($id, $bytes bytes)';
}

/// The catalogue the library verifies against, generated from `release/packs/packs.edn` (`bb dart --packs`).
abstract final class PackCatalog {
  static List<PackInfo> get all => kPackCatalogue;

  static PackInfo? byId(String id) {
    for (final pk in kPackCatalogue) {
      if (pk.id == id) return pk;
    }
    return null;
  }
}

// ------------------------------------------------------------------------------------------------ where a pack file can be downloaded (D933)
//
// ONE DEFINITION for every host (release/packs/hosting.edn; `bb packs-hosting` checks it). The content-addressed mirror serves `<base>/sha256/<hex>`; the append-only `packs` GitHub release is the
// fallback and where to download by hand to host the files yourself. The app's mirrors come after (or replace them): a base URL or a template with `{sha}`, `{id}`, `{rev}`, `{file}`.

const kMirrorR2 = 'https://emon-packs.3sln.com';
const kMirrorGitHub = 'https://github.com/3sln/emon/releases/download/packs/{id}@{rev}-{file}';

/// A mirror list as text: separated by commas or line breaks, empty items dropped.
List<String> parseMirrors(String? text) => (text ?? '').split(RegExp(r'[,\r\n]')).map((m) => m.trim()).where((m) => m.isNotEmpty).toList();

/// The URL of a file under one mirror.
String mirrorUrl(String mirror, String id, int rev, String file, String shaHex) {
  if (mirror.contains('{')) {
    return mirror.replaceAll('{sha}', shaHex).replaceAll('{id}', id).replaceAll('{rev}', '$rev').replaceAll('{file}', file);
  }
  return '${mirror.replaceFirst(RegExp(r'/+$'), '')}/sha256/$shaHex';
}

/// The known URLs of a file, best first: the default mirrors (R2, then the GitHub asset), then the app's, or only the app's when [replace] and it has any.
List<String> packFileUrls(String id, int rev, String file, String shaHex, {List<String> app = const [], bool replace = false}) {
  final list = replace && app.isNotEmpty ? app : [kMirrorR2, kMirrorGitHub, ...app];
  final out = <String>[];
  for (final m in list) {
    final u = mirrorUrl(m, id, rev, file, shaHex);
    if (!out.contains(u)) out.add(u);
  }
  return out;
}

/// One file of a requested pack: its plain name, SHA-256 (lower-case hex), size and the known URLs in priority order (the default mirror, the GitHub `packs` release asset, then the app's
/// mirrors). An app that hosts the files itself answers from these, or routes them.
class PackFileRequest {
  const PackFileRequest(this.name, this.sha256, this.bytes, this.urls);

  final String name;
  final String sha256;
  final int bytes;
  final List<String> urls;
}

/// Where a pack is (D933).
enum PackState { missing, queued, downloading, verifying, ready, failed }

/// The state of one pack, with its id, revision and engine. [done] and [total] are bytes of the whole pack; [mirror] is the URL being downloaded from; [reason] is why, when [failed];
/// [willRetry]: failed, and the next request that needs the pack tries again (a download that failed on the network; not a hash mismatch, a cancel or a refused provide).
class PackStatus {
  const PackStatus({required this.id, required this.rev, required this.engine, required this.state, this.done = 0, this.total = 0, this.mirror = '', this.reason = '', this.willRetry = false, this.byApp = false});

  final String id;
  final int rev;
  final String engine;
  final PackState state;
  final int done;
  final int total;
  final String mirror;
  final String reason;
  final bool willRetry;
  final bool byApp;

  /// 0..1.
  double get fraction => total == 0 ? 0 : done / total;

  @override
  String toString() => 'PackStatus($id@$rev ${state.name} $done/$total${mirror.isEmpty ? '' : ' $mirror'}${reason.isEmpty ? '' : ' $reason'})';
}

/// What a simple UI reads: is anything loading, how many downloads, how far along (bytes of the packs in flight).
class PackSummary {
  const PackSummary({this.activeDownloads = 0, this.queued = 0, this.verifying = 0, this.done = 0, this.total = 0});

  final int activeDownloads;
  final int queued;
  final int verifying;
  final int done;
  final int total;

  /// Anything queued, downloading or verifying.
  bool get isBusy => activeDownloads + queued + verifying > 0;

  /// 0..1 (1 when nothing is in flight).
  double get progress => total == 0 ? 1 : done / total;

  @override
  bool operator ==(Object other) => other is PackSummary && other.activeDownloads == activeDownloads && other.queued == queued && other.verifying == verifying && other.done == done && other.total == total;

  @override
  int get hashCode => Object.hash(activeDownloads, queued, verifying, done, total);
}

/// The kind of a [PackEvent].
enum PackEventKind { start, progress, done, failed, cancelled }

/// Who asked for a download.
enum PackInitiator {
  /// A conversion needed the pack.
  library,

  /// App code: [Packs.ensure].
  app,
}

/// One progress report on a download (the same stream for the library's and the app's).
class PackEvent {
  const PackEvent(this.kind, this.pack, this.engine, this.done, this.total, this.initiator, [this.message = '']);

  final PackEventKind kind;
  final String pack;
  final String engine;

  /// Bytes so far, of the whole pack.
  final int done;
  final int total;
  final PackInitiator initiator;

  /// For a failure: why.
  final String message;

  /// 0..1.
  double get fraction => total == 0 ? 0 : done / total;

  @override
  String toString() => 'PackEvent(${kind.name} $pack $done/$total)';
}

/// What a conversion lacks (the argument of a [PackNeededHook]).
class PackRequest {
  const PackRequest({required this.pack, required this.reason, required this.requestEngine, this.files = const []});

  /// The pack: its id, size and licence.
  final PackInfo pack;

  /// Each file of the pack with its name, SHA-256, size and URLs in priority order: what an app needs to host the files itself and route them.
  final List<PackFileRequest> files;

  /// `conversion`: a conversion needs it. `ensure`: [Packs.ensure] does.
  final String reason;

  /// The engine whose request needs it.
  final String requestEngine;
}

/// What to do about a pack that is missing. Every pack, including bytes you provide, is verified against the catalogue before it is used.
sealed class PackDecision {
  const PackDecision();

  /// Download it (the platform's HTTPS stack; progress on [Packs.events]).
  const factory PackDecision.fetch() = PackFetch;

  /// Use these bytes (a single-file pack) or this path (the file, or a directory holding the pack's files by their names): from your own CDN or assets.
  const factory PackDecision.provide({Uint8List? bytes, String? path}) = PackProvide;

  /// Leave it missing: the page is unread (`pack-missing:<id>`), never blank.
  const factory PackDecision.decline() = PackDecline;

  /// Read with another implementation of the same OIL engine instead.
  const factory PackDecision.substitute(OcrEngine engine) = PackSubstitute;
}

final class PackFetch extends PackDecision {
  const PackFetch();
}

final class PackProvide extends PackDecision {
  const PackProvide({this.bytes, this.path});
  final Uint8List? bytes;
  final String? path;
}

final class PackDecline extends PackDecision {
  const PackDecline();
}

final class PackSubstitute extends PackDecision {
  const PackSubstitute(this.engine);
  final OcrEngine engine;
}

/// Decides what to do about a pack a conversion lacks. Called on the isolate that opened the [Emon]; the conversion waits for the answer.
typedef PackNeededHook = FutureOr<PackDecision> Function(PackRequest request);

/// Whether and when packs are fetched (DEVLOG D885, D896). `EMON_OFFLINE=1` in the environment is [never] whatever you set.
enum PackMode {
  /// Fetch nothing and ask no hook: a missing pack leaves the page unread.
  never,

  /// Use what is cached; ask the hook (it may provide); never touch the network.
  cache,

  /// Fetch on demand (with no hook, or when the hook says fetch).
  auto,
}

/// A way to stop a download.
class CancelToken {
  bool _cancelled = false;
  final _listeners = <void Function()>[];

  bool get isCancelled => _cancelled;

  void cancel() {
    if (_cancelled) return;
    _cancelled = true;
    for (final l in List.of(_listeners)) {
      l();
    }
  }

  /// For a [PackBackend]: call [f] when the token is cancelled.
  void listen(void Function() f) => _listeners.add(f);

  /// For a [PackBackend]: stop calling [f].
  void unlisten(void Function() f) => _listeners.remove(f);
}

/// Where the packs of a process live and how they are fetched: the native [PackStore] (a directory, `dart:io`), or the web's, which has no packs
/// (the JS engines load their own models, DEVLOG D9xx).
abstract class PackBackend {
  /// Progress of every download.
  Stream<PackEvent> get events;

  /// The directory packs are kept in (empty where there is none).
  String get dir;

  /// The mode asked for.
  PackMode get mode;

  /// The mode in force: [PackMode.never] when the environment says offline, or where the platform fetches nothing.
  PackMode get effectiveMode;

  /// Whether the environment says offline (`EMON_OFFLINE=1`).
  bool get offline;

  /// Whether every file of [pack] is in the store.
  bool isInstalled(PackInfo pack);

  /// Download [pack] into a staging directory, verified.
  Future<String> fetchToStaging(PackInfo pack, {required PackInitiator initiator, CancelToken? cancel});

  /// Move a staged pack into the store.
  void install(PackInfo pack, String stagingDir);

  /// Stop the downloads that are running.
  void cancelAll();

  /// The known URLs of one file of [pack], best first (the default mirrors, then the app's).
  List<String> urls(PackInfo pack, PackFile file);

  /// The state of [pack]: what is in flight or failed, else ready (here) or missing.
  PackStatus statusOf(PackInfo pack);

  /// Every change of state of any pack.
  Stream<PackStatus> get statusChanges;

  /// The aggregate over the packs in flight.
  PackSummary summary();
}

/// App control of the packs of an [Emon]: fetch ahead, and one stream of progress.
class Packs {
  Packs(this._store, this._ensureTargets);

  final PackBackend _store;
  final List<PackInfo> Function(Iterable<String> ids) _ensureTargets;

  /// Progress of every download: the library's (a conversion needed the pack) and the app's ([ensure]). Also the platform's model
  /// downloads where the platform exposes them (ML Kit through Play services), when the plugin reports them.
  Stream<PackEvent> get events => _store.events;

  /// The directory packs are kept in.
  String get directory => _store.dir;

  PackMode get mode => _store.effectiveMode;

  /// The state of every pack ([status] with no id) or of one: missing, queued, downloading (bytes, which mirror), verifying, ready, or failed (why, and whether it will retry). Follows the
  /// downloads of the library and the app's [ensure], and bytes or a path your [PackNeededHook] provides (verifying, then ready or failed).
  List<PackStatus> status([String? id]) {
    if (id != null) {
      final pk = PackCatalog.byId(id);
      if (pk == null) throw EmonError('pack-unknown', 'no pack named $id', EmonErrorCategory.usage);
      return [_store.statusOf(pk)];
    }
    return [for (final pk in PackCatalog.all) _store.statusOf(pk)];
  }

  /// Every change of state of any pack. For a `StreamBuilder`: `initialData: packs.status()`.
  Stream<PackStatus> get statusChanges => _store.statusChanges;

  /// The aggregate over the packs in flight: [PackSummary.isBusy], [PackSummary.activeDownloads], [PackSummary.progress].
  PackSummary summary() => _store.summary();

  /// The aggregate now and after every change: for a `StreamBuilder<PackSummary>` (`initialData: packs.summary()`).
  Stream<PackSummary> get summaryChanges async* {
    var last = _store.summary();
    yield last;
    await for (final _ in _store.statusChanges) {
      final now = _store.summary();
      if (now != last) {
        last = now;
        yield now;
      }
    }
  }

  /// Whether [id] is in the store.
  bool isInstalled(String id) {
    final pk = PackCatalog.byId(id);
    return pk != null && _store.isInstalled(pk);
  }

  /// Fetch packs now. [onProgress] hears the same events as [events], for these downloads. Stops at the first failure
  /// (`pack-fetch-failed:<id>`, `pack-hash-mismatch:<id>`, `pack-fetch-cancelled:<id>`, `pack-fetch-unavailable:<id>`).
  ///
  /// Only in [PackMode.auto], and never with `EMON_OFFLINE=1`.
  Future<void> ensure(Iterable<String> ids, {void Function(PackEvent event)? onProgress, CancelToken? cancel}) async {
    if (_store.offline) throw EmonError('pack-fetch-unavailable', 'EMON_OFFLINE=1: nothing is fetched', EmonErrorCategory.usage);
    if (_store.mode != PackMode.auto) throw EmonError('pack-fetch-unavailable', 'the pack mode is ${_store.mode.name}: nothing is fetched', EmonErrorCategory.usage);
    final sub = onProgress == null ? null : _store.events.listen(onProgress);
    try {
      for (final pk in _ensureTargets(ids)) {
        if (_store.isInstalled(pk)) continue;
        final staged = await _store.fetchToStaging(pk, initiator: PackInitiator.app, cancel: cancel);
        _store.install(pk, staged);
      }
      // the stream delivers its events a microtask after they are made: let the last one reach this listener before it is removed
      await Future<void>.delayed(Duration.zero);
    } finally {
      await sub?.cancel();
    }
  }

  /// Stop the downloads that are running.
  void cancel() => _store.cancelAll();
}

/// A JSON object (what the C library reports) read as a Map.
Map<String, Object?> jsonObject(String text) => (jsonDecode(text) as Map).cast<String, Object?>();
