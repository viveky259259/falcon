import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import 'package:flutter/services.dart';
import '_h.dart';


void main() {
  testWidgets('backspace and escape', (t) async {
    await run(t, ['btn_1', 'btn_2', 'btn_3']);
    await t.sendKeyEvent(LogicalKeyboardKey.backspace);
    await t.pumpAndSettle();
    expect(display(t), '12');
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pumpAndSettle();
    expect(display(t), '0');
  });
}
