import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('comma decimal', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'comma_decimal_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, ['btn_2', 'btn_dot', 'btn_5']);
    expect(display(t), '2,5');
  });
}
