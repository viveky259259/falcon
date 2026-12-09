import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('cos 60', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_6', 'btn_0', 'btn_cos']), '0.5');
  });
  testWidgets('cos 0', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_0', 'btn_cos']), '1');
  });
}
