import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('5!', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_5', 'btn_fact']), '120');
  });
  testWidgets('0!', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_0', 'btn_fact']), '1');
  });
  testWidgets('3.5!', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_3', 'btn_dot', 'btn_5', 'btn_fact']), 'Error');
  });
}
