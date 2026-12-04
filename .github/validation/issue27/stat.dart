import 'dart:io';

Future<void> main(List<String> args) async {
  if (!Platform.isWindows || !Platform.version.startsWith('3.12.2 ')) {
    throw StateError('Expected Windows Dart 3.12.2, got ${Platform.version}');
  }

  final original = File(args[0]);
  final retimed = File(args[1]);
  if ((await original.readAsBytes()).isEmpty || (await retimed.readAsBytes()).isEmpty) {
    throw StateError('Both published hook copies must be readable and nonempty');
  }

  try {
    final time = await original.lastModified();
    throw StateError('Expected epoch-zero File.lastModified() to fail, got ${time.toUtc()}');
  } on FileSystemException catch (error) {
    if (!error.message.contains('Cannot retrieve modification time')) rethrow;
    stdout.writeln('RED: ${error.message} (${error.osError})');
  }

  final fixed = (await retimed.lastModified()).toUtc();
  if (fixed != DateTime.utc(1980, 1, 2)) {
    throw StateError('Expected the fixed archive mtime, got $fixed');
  }
  stdout.writeln('GREEN: the identical hook bytes report ${fixed.toIso8601String()}');
}
