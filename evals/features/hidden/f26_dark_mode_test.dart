import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('dark mode', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'dark_mode_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    final ctx = t.element(find.byKey(const Key('display')));
    expect(Theme.of(ctx).brightness, Brightness.dark);
  });
}
