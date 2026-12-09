import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('tap history', (t) async {
    await run(t, ['btn_1', 'btn_plus', 'btn_2', 'btn_equals', 'btn_clear']);
    await tapKey(t, 'history_item_0');
    expect(display(t), '3');
  });
}
