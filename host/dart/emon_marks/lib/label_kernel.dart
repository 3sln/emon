/// Fixed-point label kernel shared with the financial marks package.
library;

export 'package:emon_core/label_kernel_native.dart'
    if (dart.library.js_interop) 'src/labels_web.dart';
