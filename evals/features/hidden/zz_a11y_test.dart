import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import '_h.dart';

void main() {
  testWidgets('a11y: text contrast', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(textContrastGuideline));
    h.dispose();
  });
  testWidgets('a11y: android tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(androidTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: ios tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(iOSTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: labelled tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(labeledTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: 200% text, no overflow', (t) async {
    t.platformDispatcher.textScaleFactorTestValue = 2.0;
    addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
    await boot(t);
    expect(t.takeException(), isNull);
  });
}
