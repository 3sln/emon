import 'package:flutter_web_plugins/flutter_web_plugins.dart';

/// Flutter's registration for the web, where emon runs on its wasm build and needs no platform code.
class EmonFlutterWeb {
  EmonFlutterWeb._();

  /// Called by Flutter's generated web plugin registrant; there is nothing to register.
  static void registerWith(Registrar registrar) {}
}
