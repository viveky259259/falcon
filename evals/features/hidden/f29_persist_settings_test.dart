import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import 'package:shared_preferences/shared_preferences.dart';
import '_h.dart';


void main() {
  testWidgets('settings persist', (t) async {
    SharedPreferences.setMockInitialValues({});
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'decimals_2');
    await t.pageBack();
    await t.pumpAndSettle();
    await t.pumpWidget(const SizedBox());
    await boot(t);
    await tapKeys(t, ['btn_1', 'btn_divide', 'btn_3', 'btn_equals']);
    expect(display(t), '0.33');
  });
}
