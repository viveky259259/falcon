import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('123 ⌫', (t) async {
    expect(await run(t, ['btn_1', 'btn_2', 'btn_3', 'btn_backspace']), '12');
  });
  testWidgets('5 ⌫', (t) async {
    expect(await run(t, ['btn_5', 'btn_backspace']), '0');
  });
}
