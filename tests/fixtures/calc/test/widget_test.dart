import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:falcon_calc/main.dart';

void main() {
  testWidgets('12 + 3 = 15', (WidgetTester tester) async {
    await tester.pumpWidget(const CalcApp());
    for (final k in ['btn_1', 'btn_2', 'btn_plus', 'btn_3', 'btn_equals']) {
      await tester.tap(find.byKey(Key(k)));
      await tester.pump();
    }
    final display = tester.widget<Text>(find.byKey(const Key('display')));
    expect(display.data, '15');
  });
}
