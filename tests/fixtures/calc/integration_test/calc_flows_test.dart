import 'package:falcon_calc/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

Future<void> _press(WidgetTester tester, List<String> keys) async {
  for (final key in keys) {
    await tester.tap(find.byKey(Key(key)));
    await tester.pumpAndSettle();
  }
}

String _display(WidgetTester tester) =>
    tester.widget<Text>(find.byKey(const Key('display'))).data ?? '';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('12 + 3 = 15', (tester) async {
    await tester.pumpWidget(const CalcApp());
    await _press(tester, ['btn_1', 'btn_2', 'btn_plus', 'btn_3', 'btn_equals']);
    expect(_display(tester), '15');
  });

  testWidgets('7 ÷ 0 = Error', (tester) async {
    await tester.pumpWidget(const CalcApp());
    await _press(tester, ['btn_7', 'btn_divide', 'btn_0', 'btn_equals']);
    expect(_display(tester), 'Error');
  });

  testWidgets('2.5 × 4 = 10', (tester) async {
    await tester.pumpWidget(const CalcApp());
    await _press(tester, [
      'btn_2',
      'btn_dot',
      'btn_5',
      'btn_multiply',
      'btn_4',
      'btn_equals',
    ]);
    expect(_display(tester), '10');
  });

  testWidgets('C resets display to 0', (tester) async {
    await tester.pumpWidget(const CalcApp());
    await _press(tester, ['btn_9', 'btn_8', 'btn_plus', 'btn_1']);
    expect(_display(tester), '1');
    await _press(tester, ['btn_clear']);
    expect(_display(tester), '0');
  });
}
