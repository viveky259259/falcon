// Shared helpers for the 50-feature benchmark's hidden tests.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';

/// Pump the app on a large surface so every control is on screen.
Future<void> boot(WidgetTester t, {Widget? app}) async {
  t.view.physicalSize = const Size(1600, 3200);
  t.view.devicePixelRatio = 2.0;
  addTearDown(t.view.reset);
  await t.pumpWidget(app ?? const CalcApp());
  await t.pumpAndSettle();
}

Future<void> tapKey(WidgetTester t, String key, {bool long = false}) async {
  final f = find.byKey(Key(key));
  await t.ensureVisible(f);
  await t.pumpAndSettle();
  if (long) {
    await t.longPress(f);
  } else {
    await t.tap(f);
  }
  await t.pumpAndSettle();
}

Future<void> tapKeys(WidgetTester t, List<String> keys) async {
  for (final k in keys) {
    await tapKey(t, k);
  }
}

String textOf(WidgetTester t, String key) {
  final w = t.widget(find.byKey(Key(key)));
  if (w is Text) return w.data ?? w.textSpan?.toPlainText() ?? '';
  final texts = find.descendant(of: find.byKey(Key(key)), matching: find.byType(Text));
  return t.widgetList<Text>(texts).map((e) => e.data ?? '').join(' ');
}

String display(WidgetTester t) => textOf(t, 'display');

/// Boot, press `keys`, return the display.
Future<String> run(WidgetTester t, List<String> keys) async {
  await boot(t);
  await tapKeys(t, keys);
  return display(t);
}

/// Digits of a number as keys: '12.5' -> btn_1, btn_2, btn_dot, btn_5.
List<String> digits(String n) =>
    n.split('').map((c) => c == '.' ? 'btn_dot' : 'btn_$c').toList();
