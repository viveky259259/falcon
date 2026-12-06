import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('2+3= undo', (t) async {
    expect(await run(t, ['btn_2', 'btn_plus', 'btn_3', 'btn_equals', 'btn_undo']), '3');
  });
  testWidgets('2+3= undo =', (t) async {
    expect(await run(t, ['btn_2', 'btn_plus', 'btn_3', 'btn_equals', 'btn_undo', 'btn_equals']), '5');
  });
}
