import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('separators', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'separators_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, ['btn_1', 'btn_2', 'btn_3', 'btn_4', 'btn_5', 'btn_6', 'btn_7']);
    expect(display(t), '1,234,567');
  });
}
