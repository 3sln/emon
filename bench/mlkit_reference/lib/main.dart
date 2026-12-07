import 'package:flutter/widgets.dart';
import 'package:receipt_bench_common/bench_screen.dart';
import 'benchmark.dart';

void main() =>
    runApp(BenchScreen(title: 'mlkit_receipt_reference', run: runBenchmark));
