import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';

Future<String> press(WidgetTester tester, List<String> keys) async {
  await tester.pumpWidget(const CalcApp());
  await tester.pump(const Duration(milliseconds: 50));
  for (final k in keys) {
    await tester.tap(find.byKey(Key(k)));
    await tester.pump();
  }
  await tester.pump(const Duration(milliseconds: 50));
  return tester.widget<Text>(find.byKey(const Key('display'))).data ?? '';
}
