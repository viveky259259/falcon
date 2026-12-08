import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('sin 30', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_3', 'btn_0', 'btn_sin']), '0.5');
  });
  testWidgets('sin 90', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_9', 'btn_0', 'btn_sin']), '1');
  });
}
