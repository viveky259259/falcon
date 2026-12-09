import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('∛27', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_2', 'btn_7', 'btn_cbrt']), '3');
  });
  testWidgets('∛-8', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_8', 'btn_sign', 'btn_cbrt']), '-2');
  });
}
