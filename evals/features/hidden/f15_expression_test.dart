import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('expression line', (t) async {
    await run(t, ['btn_1', 'btn_2', 'btn_plus']);
    expect(textOf(t, 'expression'), '12 +');
    await tapKeys(t, ['btn_3', 'btn_equals']);
    expect(textOf(t, 'expression'), '12 + 3 =');
  });
}
