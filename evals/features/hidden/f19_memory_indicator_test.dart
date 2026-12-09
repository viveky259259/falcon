import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('memory indicator', (t) async {
    await run(t, ['btn_5', 'btn_mplus']);
    expect(textOf(t, 'memory_indicator'), 'M');
    await tapKey(t, 'btn_mc');
    final f = find.byKey(const Key('memory_indicator'));
    expect(f.evaluate().isEmpty || textOf(t, 'memory_indicator').trim().isEmpty, isTrue);
  });
}
