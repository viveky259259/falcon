import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('2 decimals', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'decimals_2');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, ['btn_2', 'btn_divide', 'btn_3', 'btn_equals']);
    expect(display(t), '0.67');
  });
}
