import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('1/3', (t) async {
    expect(await run(t, ['btn_1', 'btn_divide', 'btn_3', 'btn_equals']), '0.3333333333');
  });
  testWidgets('2/4', (t) async {
    expect(await run(t, ['btn_2', 'btn_divide', 'btn_4', 'btn_equals']), '0.5');
  });
}
