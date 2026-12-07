import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:receipt_bench_common/receipt_bench_common.dart';
import 'package:mlkit_receipt_reference/benchmark.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  testWidgets('record every benchmark pass', (tester) async {
    final result = await runBenchmark();
    expect(result['complete'], isTrue);
    expect(result['passes'], hasLength(repeatCount));
  }, timeout: const Timeout(Duration(minutes: 30)));
}
