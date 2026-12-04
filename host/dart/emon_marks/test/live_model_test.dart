import 'package:emon_core/emon_core.dart';
import 'package:emon_marks/emon_marks.dart';
import 'package:test/test.dart';

void main() {
  test(
    'saved and live routes attach the same marks through native output',
    () async {
      final emon = await Emon.open(pdfium: false, packMode: PackMode.never);
      addTearDown(emon.close);
      final original = await emon.convert(
        EmonInput.file('../../../samples/invoice.pdf'),
        const ConvertOptions(ocr: OcrMode.never),
      );
      addTearDown(original.dispose);

      const aliases = {
        'invoice': ['invoice'],
      };
      final annotator = MarkAnnotator(
        recognizers: {
          'sample': MarkRecognizer(
            outputTags: aliases.keys,
            input: MarkInput.block,
            initialize: (_) => (candidate) {
              final alias = aliases['invoice']!.single;
              final offset = candidate.text.toLowerCase().indexOf(alias);
              if (offset < 0) return <MarkRecognition>[];
              return [
                MarkRecognition(
                  tag: 'invoice',
                  span: MarkSpan(
                    start: candidate.text.substring(0, offset).runes.length,
                    length: alias.runes.length,
                  ),
                ),
              ];
            },
          ),
        },
      );

      final saved = await annotator.annotateModelJson(
        await original.object() as ModelJson,
      );
      final marked = await annotator.annotateModel(original);
      addTearDown(marked.dispose);
      expect(await marked.object(), saved);
      expect(saved['emon'], '1.3');
      expect(await marked.html(), contains('data-emon-marks='));
      expect(await original.html(), isNot(contains('data-emon-marks=')));

      final rerun = await annotator.annotateModel(marked);
      addTearDown(rerun.dispose);
      expect(await rerun.object(), saved);
    },
  );
}
