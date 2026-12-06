import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('2+3==', (t) async {
    expect(await run(t, ['btn_2', 'btn_plus', 'btn_3', 'btn_equals', 'btn_equals']), '8');
  });
  testWidgets('10-1===', (t) async {
    expect(await run(t, ['btn_1', 'btn_0', 'btn_minus', 'btn_1', 'btn_equals', 'btn_equals', 'btn_equals']), '7');
  });
}
