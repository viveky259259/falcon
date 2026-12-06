import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('10 mod 3', (t) async {
    expect(await run(t, ['btn_1', 'btn_0', 'btn_mod', 'btn_3', 'btn_equals']), '1');
  });
  testWidgets('7.5 mod 2', (t) async {
    expect(await run(t, ['btn_7', 'btn_dot', 'btn_5', 'btn_mod', 'btn_2', 'btn_equals']), '1.5');
  });
}
