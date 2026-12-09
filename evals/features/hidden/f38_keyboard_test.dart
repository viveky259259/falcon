import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import 'package:flutter/services.dart';
import '_h.dart';


void main() {
  testWidgets('numpad 1+2 enter', (t) async {
    await boot(t);
    for (final k in [LogicalKeyboardKey.numpad1, LogicalKeyboardKey.numpadAdd, LogicalKeyboardKey.numpad2, LogicalKeyboardKey.enter]) {
      await t.sendKeyEvent(k);
      await t.pumpAndSettle();
    }
    expect(display(t), '3');
  });
}
