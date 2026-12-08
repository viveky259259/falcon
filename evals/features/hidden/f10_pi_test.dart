import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('π', (t) async {
    expect(await run(t, ['btn_pi']), '3.1415926536');
  });
  testWidgets('π×2', (t) async {
    expect(await run(t, ['btn_pi', 'btn_multiply', 'btn_2', 'btn_equals']), '6.2831853072');
  });
}
