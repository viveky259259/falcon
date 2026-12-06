import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('long press clear', (t) async {
    await run(t, ['btn_5', 'btn_mplus', 'btn_plus', 'btn_1', 'btn_equals']);
    await tapKey(t, 'btn_clear', long: true);
    expect(find.byKey(const Key('history_item_0')), findsNothing);
    await tapKey(t, 'btn_mr');
    expect(display(t), '0');
  });
}
