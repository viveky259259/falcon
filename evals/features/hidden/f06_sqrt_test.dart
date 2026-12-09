import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('√16', (t) async {
    expect(await run(t, ['btn_1', 'btn_6', 'btn_sqrt']), '4');
  });
  testWidgets('√2', (t) async {
    expect(await run(t, ['btn_2', 'btn_sqrt']), '1.4142135624');
  });
  testWidgets('√-9', (t) async {
    expect(await run(t, ['btn_9', 'btn_sign', 'btn_sqrt']), 'Error');
  });
}
