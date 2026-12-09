import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import 'package:flutter/services.dart';
import '_h.dart';


void main() {
  testWidgets('copy', (t) async {
    String? clip;
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') clip = (call.arguments as Map)['text'] as String?;
      if (call.method == 'Clipboard.getData') return {'text': clip};
      return null;
    });
    await run(t, ['btn_4', 'btn_2', 'btn_copy']);
    expect(clip, '42');
  });
}
