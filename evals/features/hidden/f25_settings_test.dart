import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('settings opens and closes', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    expect(find.byKey(const Key('settings_page')), findsOneWidget);
    await t.pageBack();
    await t.pumpAndSettle();
    expect(find.byKey(const Key('display')), findsOneWidget);
  });
}
