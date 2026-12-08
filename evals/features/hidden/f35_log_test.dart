import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('log 100', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_1', 'btn_0', 'btn_0', 'btn_log']), '2');
  });
  testWidgets('log 0', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_0', 'btn_log']), 'Error');
  });
}
