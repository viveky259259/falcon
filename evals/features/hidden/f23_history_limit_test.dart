import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('history keeps 10', (t) async {
    await boot(t);
    for (var i = 0; i < 12; i++) {
      await tapKeys(t, ['btn_1', 'btn_plus', 'btn_1', 'btn_equals', 'btn_clear']);
    }
    expect(find.byKey(const Key('history_item_9')), findsOneWidget);
    expect(find.byKey(const Key('history_item_10')), findsNothing);
  });
}
