import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('5 ±', (t) async {
    expect(await run(t, ['btn_5', 'btn_sign']), '-5');
  });
  testWidgets('5 ± ±', (t) async {
    expect(await run(t, ['btn_5', 'btn_sign', 'btn_sign']), '5');
  });
  testWidgets('3 ± + 5 =', (t) async {
    expect(await run(t, ['btn_3', 'btn_sign', 'btn_plus', 'btn_5', 'btn_equals']), '2');
  });
}
