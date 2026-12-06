import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('ln 1', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_1', 'btn_ln']), '0');
  });
  testWidgets('ln 0', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_0', 'btn_ln']), 'Error');
  });
}
