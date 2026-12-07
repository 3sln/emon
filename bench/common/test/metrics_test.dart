import 'package:flutter_test/flutter_test.dart';
import 'package:receipt_bench_common/receipt_bench_common.dart';

void main() {
  test('overlapping callbacks count wall time once and clip to convert', () {
    final result = summarizeIntervals(
      [
        {'start_us': 0, 'end_us': 30},
        {'start_us': 20, 'end_us': 60},
        {'start_us': 90, 'end_us': 120},
        {'start_us': 80},
      ],
      10,
      100,
    );
    expect(result['callback_sum_us'], 70);
    expect(result['callback_union_us'], 60);
    expect(result['outside_callback_union_us'], 30);
    expect(result['completed_callbacks'], 3);
  });
  test('empty callbacks and medians remain explicit', () {
    expect(summarizeIntervals([], 10, 110)['outside_callback_union_us'], 100);
    expect(median([9, 2, 4]), 4);
    expect(median([2, 9]), 5.5);
    expect(() => median([]), throwsArgumentError);
  });
}
