import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('clear history', (t) async {
    await run(t, ['btn_1', 'btn_plus', 'btn_2', 'btn_equals', 'btn_clear_history']);
    expect(find.byKey(const Key('history_item_0')), findsNothing);
  });
}
