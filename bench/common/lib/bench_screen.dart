import 'dart:convert';
import 'package:flutter/material.dart';

class BenchScreen extends StatefulWidget {
  const BenchScreen({super.key, required this.title, required this.run});
  final String title;
  final Future<Map<String, Object?>> Function() run;
  @override
  State<BenchScreen> createState() => _BenchScreenState();
}

class _BenchScreenState extends State<BenchScreen> {
  String output = 'Prepare a fixture with bench/prepare.py, then run.';
  bool busy = false;
  Future<void> execute() async {
    setState(() {
      busy = true;
      output = 'Running; see BENCH_RESULT in stdout.';
    });
    try {
      final result = await widget.run();
      if (mounted)
        setState(
          () => output = const JsonEncoder.withIndent('  ').convert(result),
        );
    } catch (error) {
      if (mounted) setState(() => output = '$error');
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    home: Scaffold(
      appBar: AppBar(title: Text(widget.title)),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          children: [
            ElevatedButton(
              onPressed: busy ? null : execute,
              child: const Text('Run benchmark'),
            ),
            Expanded(
              child: SingleChildScrollView(child: SelectableText(output)),
            ),
          ],
        ),
      ),
    ),
  );
}
